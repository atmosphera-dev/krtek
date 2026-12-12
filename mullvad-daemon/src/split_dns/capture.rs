//! Capture-owned DNS attachment. Profile projection belongs to its capture owner.
use super::home_path::HomeDnsPath;
use super::{
    managed::ManagedResolvers,
    udp::{self, UdpDecision},
    udp_work::HomeUdpWork,
};
use crate::local_delivery::DeliveryAuthority;
use std::{io, net::IpAddr, sync::Arc};
use talpid_lan_forwarder::{
    Transport,
    packet_receiver::{CompletedDatagram, PacketReceiver, dns_endpoints},
};
use talpid_tunnel::android_frontend::{DnsFuture, DnsReceiver};
use talpid_tunnel::packet_attachment::AttachmentBroker;
use talpid_types::relay_flow::{
    RelayBufferAllocator, RelayCapture, RelayIngressOriginal, RelaySink,
};

pub(crate) struct CaptureDns {
    authority: Arc<DeliveryAuthority>,
    buffers: Arc<dyn RelayBufferAllocator>,
    receiver: Option<PacketReceiver>,
    work: Option<HomeUdpWork>,
    original: Option<CompletedDatagram>,
    path: Arc<dyn HomeDnsPath>,
    tcp: Option<super::tcp::TcpWork>,
    tcp_next: bool,
    system: Option<Arc<super::system::SystemIo>>,
    broker: Option<AttachmentBroker>,
    managed: Option<Arc<ManagedResolvers>>,
    partial: bool,
}

impl CaptureDns {
    pub(crate) fn new(
        authority: Arc<DeliveryAuthority>,
        buffers: Arc<dyn RelayBufferAllocator>,
        path: Arc<dyn HomeDnsPath>,
    ) -> Self {
        Self {
            authority,
            buffers,
            receiver: None,
            work: None,
            original: None,
            path,
            tcp: None,
            tcp_next: false,
            system: None,
            broker: None,
            managed: None,
            partial: false,
        }
    }
    pub(crate) fn with_system(
        mut self,
        platform: Arc<dyn talpid_tunnel::android_frontend::FrontendPlatform>,
    ) -> Self {
        self.system = Some(Arc::new(super::system::SystemIo::new(
            platform,
            self.buffers.clone(),
        )));
        self
    }

    pub(crate) fn with_broker(mut self, broker: AttachmentBroker) -> Self {
        self.broker = Some(broker);
        self
    }

    fn replace_managed(&mut self, next: Option<Arc<ManagedResolvers>>) {
        if let Some(old) = std::mem::replace(&mut self.managed, next) {
            old.retire();
            if let Some(work) = &mut self.work {
                work.retire_alias(old.alias);
            }
        }
        if let Some(tcp) = &mut self.tcp {
            tcp.set_managed(self.managed.clone());
        }
        self.reset_inputs();
    }
}

impl DnsReceiver for CaptureDns {
    fn set_partial(&mut self, partial: bool) {
        if let Some(system) = &self.system {
            system
                .partial
                .store(partial, std::sync::atomic::Ordering::Release);
        }
        if std::mem::replace(&mut self.partial, partial) != partial
            && let Some(managed) = &self.managed
        {
            self.replace_managed(Some(Arc::new(ManagedResolvers::new(
                managed.alias,
                &managed.addresses,
            ))));
        }
        self.revalidate();
    }
    fn set_managed_home_dns(&mut self, managed: Option<(IpAddr, &[IpAddr])>) {
        if self
            .managed
            .as_ref()
            .map(|state| (state.alias, state.addresses.as_ref()))
            != managed
        {
            self.replace_managed(
                managed.map(|(alias, ips)| Arc::new(ManagedResolvers::new(alias, ips))),
            );
        }
    }
    fn candidate(&self, bytes: &[u8], advertised: &[IpAddr]) -> bool {
        if let Ok(packet) = talpid_lan_forwarder::packet::parse(bytes)
            && let Some(current) = self.tcp.as_ref().and_then(|tcp| tcp.egress(packet.flow))
        {
            return !current;
        }
        if let Some(managed) = &self.managed
            && talpid_netstack::raw_packet::inspect(bytes)
                .is_ok_and(|ip| ip.destination() == Some(managed.alias))
        {
            // The synthetic destination is never routed to any real network.
            return true;
        }
        if !self.authority.dns_enabled()
            || !talpid_netstack::raw_packet::inspect(bytes).is_ok_and(|ip| {
                ip.destination()
                    .is_some_and(|destination| advertised.contains(&destination))
            })
        {
            return false;
        }
        match dns_endpoints(bytes) {
            Ok(Some(_)) => !talpid_lan_forwarder::packet::parse(bytes).is_ok_and(|packet| {
                packet.flow.destination.port() != 53
                    || self.tcp.as_ref().is_some_and(|tcp| tcp.owns(packet.flow))
            }),
            // A validation refusal is not evidence of ordinary traffic. Once
            // selected by resolver destination, ambiguous input stays here and
            // ingest refuses it before any Home authority or carrier release.
            Err(_) => true,
            Ok(None) => false,
        }
    }

    fn ingest(
        &mut self,
        bytes: &[u8],
        advertised: &[IpAddr],
        capture: &RelayCapture,
        replies: Arc<dyn RelayBufferAllocator>,
        mtu: u16,
    ) -> bool {
        if let Ok(packet) = talpid_lan_forwarder::packet::parse(bytes)
            && let Some(current) = self.tcp.as_ref().and_then(|tcp| tcp.egress(packet.flow))
        {
            return !current;
        }
        let Ok(Some((source, destination))) = dns_endpoints(bytes) else {
            return true;
        };
        let alias = self
            .managed
            .as_ref()
            .filter(|state| destination == state.alias);
        let context = if alias.is_some() {
            self.authority
                .managed_home_dns_input(source, destination, &*self.buffers)
        } else {
            self.authority
                .dns_input(source, destination, &*self.buffers)
        };
        let Ok(context) = context else {
            return true;
        };
        if self.receiver.is_none() {
            let Ok(receiver) = PacketReceiver::new(self.buffers.clone(), mtu) else {
                return true;
            };
            self.receiver = Some(receiver);
            if self.work.is_none() {
                self.work = Some(HomeUdpWork::new(
                    Some(self.path.clone()),
                    capture.clone(),
                    self.buffers.clone(),
                    replies.clone(),
                ));
            }
        }
        let receiver = self.receiver.as_mut().expect("DNS input owner");
        if let Ok(Some(input)) = receiver.ingest(context.scope(), bytes)
            && let Ok(packet) = input.packet()
        {
            if packet.flow.transport == Transport::Tcp {
                let egress = self.tcp.as_ref().and_then(|tcp| tcp.egress(packet.flow));
                if egress == Some(false) {
                    return true;
                }
                if packet.flow.destination.port() != 53
                    && !(alias.is_some() && packet.flow.destination.port() == 853)
                {
                    if alias.is_none() {
                        self.original = Some(input);
                    }
                } else if egress == Some(true) {
                    self.original = Some(input);
                } else {
                    if self.tcp.is_none() {
                        self.tcp = super::tcp::TcpWork::new(
                            self.authority.clone(),
                            self.buffers.clone(),
                            self.path.clone(),
                            capture.clone(),
                            mtu,
                            self.system.clone(),
                        )
                        .ok();
                        if let Some(tcp) = &mut self.tcp {
                            tcp.set_managed(self.managed.clone());
                        }
                    }
                    if let (Some(tcp), Ok(normalized)) =
                        (&mut self.tcp, input.tcp_packet(&*self.buffers))
                    {
                        tcp.ingest(&normalized);
                    }
                }
                return true;
            }
            if alias.is_some() && packet.flow.destination.port() != 53 {
                return true;
            }
            match udp::inspect(
                Some(&context),
                advertised,
                packet.flow.source,
                packet.flow.destination,
                packet.payload,
            ) {
                UdpDecision::PassThrough(original) => {
                    debug_assert_eq!(original, packet.payload);
                    if let Some(managed) = alias {
                        let work = self.work.as_mut().expect("DNS work owner");
                        if self.partial {
                            if let Some(system) = &self.system
                                && context.system_allowed()
                            {
                                let _ = work.submit_managed(
                                    system,
                                    managed.clone(),
                                    input,
                                    context.scope().clone(),
                                );
                            }
                        } else if let Some(broker) = &self.broker
                            && context.mullvad_allowed()
                        {
                            let _ = work.submit_mullvad(broker, managed.clone(), input, &context);
                        }
                    } else if let Some(system) = &self.system
                        && packet.flow.destination.port() == 53
                        && system.is_partial()
                    {
                        let _ = self.work.as_mut().expect("DNS work owner").submit_system(
                            system.clone(),
                            input,
                            context.scope().clone(),
                        );
                    } else {
                        self.original = Some(input);
                    }
                }
                UdpDecision::Drop => {}
                UdpDecision::Intercept(query) => {
                    let limit = if source.is_ipv4() { 65507 } else { 65487 };
                    let _ = self
                        .work
                        .as_mut()
                        .expect("DNS work owner")
                        .submit(*query, input, true, limit);
                }
            }
        }
        true
    }

    fn original(&mut self) -> Option<RelayIngressOriginal> {
        let input = self.original.as_mut()?;
        match input.pop_original() {
            Ok(Some(bytes)) => Some(bytes),
            _ => {
                self.original.take();
                None
            }
        }
    }
    fn has_original(&self) -> bool {
        self.original.is_some()
    }
    fn has_output(&self) -> bool {
        self.work.as_ref().is_some_and(HomeUdpWork::has_output)
            || self
                .tcp
                .as_ref()
                .is_some_and(super::tcp::TcpWork::has_output)
    }
    fn set_mtu(&mut self, mtu: u16) -> Result<(), talpid_lan_forwarder::Refused> {
        if let Some(tcp) = &mut self.tcp {
            tcp.set_mtu(mtu)?;
        }
        if let Some(receiver) = &mut self.receiver {
            receiver
                .set_mtu(mtu)
                .map_err(|_| talpid_lan_forwarder::Refused::PreparationFailed)?;
        }
        Ok(())
    }
    fn reset_inputs(&mut self) {
        if let Some(tcp) = &mut self.tcp {
            tcp.revalidate();
        }
        self.original.take();
        self.receiver.take();
        if let Some(work) = &mut self.work {
            work.revalidate();
        }
    }
    fn revalidate(&mut self) {
        if let Some(tcp) = &mut self.tcp {
            tcp.revalidate();
        }
        if let Some(receiver) = &mut self.receiver {
            receiver.revalidate();
        }
        if let Some(work) = &mut self.work {
            work.revalidate();
        }
        if self.original.as_ref().is_some_and(|input| !input.current()) {
            self.original.take();
        }
    }
    fn process(&mut self) {
        self.revalidate();
        if let Some(tcp) = &mut self.tcp {
            tcp.process();
        }
        if let (Some(work), Some(receiver)) = (&mut self.work, &mut self.receiver) {
            work.process(receiver);
        }
    }
    fn wait(&mut self) -> DnsFuture<'_, ()> {
        Box::pin(async move {
            tokio::select! {
                _ = async { match &mut self.tcp { Some(tcp) => tcp.wait().await, None => std::future::pending().await } } => {},
                _ = async { match &mut self.work { Some(work) => work.wait().await, None => std::future::pending().await } } => {},
                _ = async { match &mut self.receiver { Some(receiver) => receiver.wait().await, None => std::future::pending().await } } => {},
            }
        })
    }
    fn write_output(
        &mut self,
        sink: &RelaySink,
        write: &mut dyn FnMut(&[u8]) -> io::Result<usize>,
    ) -> io::Result<bool> {
        if let Some(tcp) = &mut self.tcp
            && tcp.has_output()
            && (self.tcp_next || !self.work.as_ref().is_some_and(HomeUdpWork::has_output))
        {
            let result = tcp.write_output(sink, write);
            if matches!(result, Ok(true)) {
                self.tcp_next = false;
            }
            return result;
        }
        match &mut self.work {
            Some(work) => {
                let result = work.write_output(sink, write);
                if matches!(result, Ok(true)) {
                    self.tcp_next = true;
                }
                result
            }
            None => Ok(false),
        }
    }
    fn close(&mut self) -> DnsFuture<'_, io::Result<()>> {
        Box::pin(async move {
            self.original.take();
            if let Some(tcp) = &mut self.tcp {
                tcp.close().await;
            }
            let home = match &mut self.work {
                Some(work) => work.close().await,
                None => Ok(()),
            };
            self.receiver.take();
            let system = match &self.system {
                Some(system) => system.io.close().await,
                None => Ok(()),
            };
            home.and(system)
        })
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
