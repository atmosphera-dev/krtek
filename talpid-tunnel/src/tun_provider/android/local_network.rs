//! JNI names and socket preparation codes shared with TalpidVpnService.
use super::{Error, VpnServiceConfig};
use crate::tun_provider::AppliedTun;
use jnix::{
    FromJava, IntoJava, JnixEnv,
    jni::objects::{AutoLocal, JObject, JValue},
};
use std::os::fd::RawFd;
use talpid_types::{android::AndroidContext, capture_network::SetUpBlock};
mod descriptor;
mod jni_call;
mod system_dns;
use jni_call::handled;

pub const METHODS: [(&str, &str); 9] = [
    (
        "openLocalFrontend",
        "(J[Ljava/lang/String;[Ljava/lang/String;Ljava/util/ArrayList;)Lnet/mullvad/talpid/model/CreateTunResult;",
    ),
    ("finishLocalFrontend", "(J)V"),
    ("isLocalFrontendActive", "()Z"),
    ("prepareLocalSocket", "(IJJZ)I"),
    (
        "openSecuredFrontend",
        "(JLnet/mullvad/talpid/model/TunConfig;)Lnet/mullvad/talpid/model/CreateTunResult;",
    ),
    ("bindLocalFrontend", "(JLjava/lang/String;)Z"),
    (
        "handoverLocalFrontend",
        "(JJ[Ljava/lang/String;[Ljava/lang/String;Ljava/util/ArrayList;)Lnet/mullvad/talpid/model/CaptureHandoverResult;",
    ),
    (
        "handoverSecuredFrontend",
        "(JJLnet/mullvad/talpid/model/TunConfig;)Lnet/mullvad/talpid/model/CaptureHandoverResult;",
    ),
    descriptor::TAKE,
];

fn string_array<'a, 'b>(
    env: &'b jnix::jni::JNIEnv<'a>,
    name: &'static str,
    values: &[String],
) -> Result<AutoLocal<'a, 'b>, Error> {
    let size = i32::try_from(values.len()).map_err(|_| Error::TunnelDeviceError)?;
    let array = env
        .new_object_array(size, "java/lang/String", JObject::null())
        .map_err(|e| Error::CallMethod(name, e))?;
    let array = env.auto_local(JObject::from(array));
    // Guard the array before any fallible element conversion on this attached thread.
    for (index, value) in values.iter().enumerate() {
        let string = env
            .new_string(value)
            .map_err(|e| Error::CallMethod(name, e))?;
        let string = env.auto_local(JObject::from(string));
        env.set_object_array_element(array.as_obj().into_inner(), index as i32, string.as_obj())
            .map_err(|e| Error::CallMethod(name, e))?;
    }
    Ok(array)
}

fn decode_error(error: descriptor::DecodeError) -> Error {
    match error {
        descriptor::DecodeError::Jni(error) => Error::CallMethod("capture result", error),
        descriptor::DecodeError::InvalidResult => Error::TunnelDeviceError,
    }
}

fn decode_descriptor(
    env: &jnix::jni::JNIEnv<'_>,
    result: JObject<'_>,
) -> Result<descriptor::DecodedDescriptor, Error> {
    use descriptor::OpenResult;
    match descriptor::decode(env, result).map_err(decode_error)? {
        OpenResult::Descriptor(fd) => Ok(fd),
        OpenResult::EstablishError => Err(Error::TunnelDeviceError),
        OpenResult::OtherLegacyAlwaysOnVpn => Err(Error::OtherLegacyAlwaysOnVpn),
        OpenResult::OtherAlwaysOnApp(app_name) => Err(Error::OtherAlwaysOnApp { app_name }),
        OpenResult::NotPrepared => Err(Error::NotPrepared),
    }
}

pub enum FrontendHandoverConfig<'a> {
    Partial(&'a super::super::PartialConfig),
    Secured(crate::tun_provider::TunConfig),
}

pub struct FrontendHandoverResult {
    pub descriptor: Result<AppliedTun, Error>,
    pub predecessor_retained: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error("Local observation changed")]
    Stale,
    #[error("Socket protection failed")]
    ProtectFailed,
    #[error("Socket binding failed")]
    BindFailed,
    #[error("Local frontend is inactive")]
    Inactive,
    #[error("Invalid socket preparation result")]
    InvalidResult,
    #[error("Local socket JNI call failed")]
    Platform(#[source] Error),
}

#[derive(Clone)]
pub struct LocalNetworkPlatform {
    context: AndroidContext,
}

impl LocalNetworkPlatform {
    pub(crate) fn set_capture_lifetime(&self, wanted: bool) -> Result<(), Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "setCaptureServiceLifetime";
        handled(&env, name, || {
            let accepted = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    "(Z)Z",
                    &[JValue::Bool(wanted.into())],
                )
                .and_then(|value| value.z())
                .map_err(|error| Error::CallMethod(name, error))?;
            accepted.then_some(()).ok_or(Error::TunnelDeviceError)
        })
    }

    pub fn home_network(
        &self,
    ) -> tokio::sync::watch::Receiver<Option<std::sync::Arc<talpid_types::home_network::HomeNetwork>>>
    {
        self.context.capture_network.home_network().subscribe()
    }

    pub fn observe_home_network(
        &self,
        observer: talpid_types::home_network::HomeSelectionObserver,
    ) {
        self.context
            .capture_network
            .home_network()
            .observe(observer);
    }

    pub fn resolve_home_endpoint(
        &self,
        token: i64,
        host: &str,
    ) -> Result<Option<std::net::IpAddr>, Error> {
        use std::net::IpAddr;

        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "resolveHomeEndpoint";
        handled(&env, name, || {
            let host = env
                .new_string(host)
                .map_err(|e| Error::CallMethod(name, e))?;
            let host = env.auto_local(JObject::from(host));
            let bytes = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    "(JLjava/lang/String;)[B",
                    &[JValue::Long(token), JValue::Object(host.as_obj())],
                )
                .and_then(|value| value.l())
                .map_err(|e| Error::CallMethod(name, e))?;
            if bytes.is_null() {
                return Ok(None);
            }
            let bytes = env.auto_local(bytes);
            let address = env
                .convert_byte_array(bytes.as_obj().into_inner())
                .map_err(|e| Error::CallMethod(name, e))?;
            let address = match address.as_slice() {
                [a, b, c, d] => IpAddr::from([*a, *b, *c, *d]),
                bytes if bytes.len() == 16 => {
                    IpAddr::from(<[u8; 16]>::try_from(bytes).expect("IPv6 bytes"))
                }
                _ => return Err(Error::TunnelDeviceError),
            };
            Ok(Some(address))
        })
    }

    pub fn prepare_home_socket(&self, fd: RawFd, token: i64) -> Result<(), Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "prepareHomeSocket";
        handled(&env, name, || {
            let code = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    "(IJ)I",
                    &[JValue::Int(fd), JValue::Long(token)],
                )
                .and_then(|value| value.i())
                .map_err(|e| Error::CallMethod(name, e))?;
            if code == 0 {
                Ok(())
            } else {
                Err(Error::TunnelDeviceError)
            }
        })
    }

    pub fn system_dns_snapshot(
        &self,
    ) -> Result<Option<crate::android_frontend::SystemDnsSnapshot>, Error> {
        self.read_dns_snapshot("systemDnsSnapshot")
    }

    pub fn own_dns_snapshot(
        &self,
    ) -> Result<Option<crate::android_frontend::SystemDnsSnapshot>, Error> {
        self.read_dns_snapshot("ownSystemDnsSnapshot")
    }

    pub fn dns_probe_system_snapshot(
        &self,
    ) -> Result<Option<crate::android_frontend::SystemDnsSnapshot>, Error> {
        self.read_dns_snapshot("dnsProbeSystemSnapshot")
    }

    fn read_dns_snapshot(
        &self,
        name: &'static str,
    ) -> Result<Option<crate::android_frontend::SystemDnsSnapshot>, Error> {
        let env = JnixEnv::from(
            self.context
                .jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );
        handled(&env, name, || {
            let result = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    "()Lnet/mullvad/talpid/model/SystemDnsSnapshot;",
                    &[],
                )
                .map_err(|e| Error::CallMethod(name, e))?;
            let object = result.l().map_err(|e| Error::CallMethod(name, e))?;
            let object = env.auto_local(object);
            system_dns::decode(&env, object.as_obj(), || {
                crate::android_frontend::SystemDnsSnapshot::from_java(
                    &env,
                    JValue::Object(object.as_obj()),
                )
            })
            .map_err(|()| Error::TunnelDeviceError)
        })
    }

    /// Serialize one synchronous DNS operation with VPN establishment and retirement.
    /// No continuation may retain this monitor across an await.
    pub fn with_dns_capture_epoch<T>(&self, f: impl FnOnce(i64) -> T) -> Result<T, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let service = self.context.vpn_service.as_obj();
        let name = "ownDnsCaptureEpoch";
        let _guard = env
            .lock_obj(service)
            .map_err(|e| Error::CallMethod(name, e))?;
        let epoch = handled(&env, name, || {
            env.call_method(service, name, "()J", &[])
                .and_then(|value| value.j())
                .map_err(|e| Error::CallMethod(name, e))
        })?;
        Ok(f(epoch))
    }

    pub fn report_ranges_waiting(&self, waiting: bool) -> Result<(), Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "setRangesWaiting";
        handled(&env, name, || {
            env.call_method(
                self.context.vpn_service.as_obj(),
                name,
                "(Z)V",
                &[JValue::Bool(waiting.into())],
            )
            .map_err(|e| Error::CallMethod(name, e))?;
            Ok(())
        })
    }

    pub fn capture_set_up_block(&self) -> Result<Option<SetUpBlock>, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "captureSetUpBlock";
        handled(&env, name, || {
            env.call_method(self.context.vpn_service.as_obj(), name, "()I", &[])
                .and_then(|value| value.i())
                .map(|value| match value {
                    1 => Some(SetUpBlock::OtherVpn),
                    2 => Some(SetUpBlock::NoPermission),
                    _ => None,
                })
                .map_err(|e| Error::CallMethod(name, e))
        })
    }

    pub fn weather_lockdown(&self) -> Result<Option<bool>, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "ownWeatherLockdown";
        handled(&env, name, || {
            env.call_method(self.context.vpn_service.as_obj(), name, "()I", &[])
                .and_then(|value| value.i())
                .map(|value| match value {
                    0 => Some(false),
                    1 => Some(true),
                    _ => None,
                })
                .map_err(|e| Error::CallMethod(name, e))
        })
    }

    pub fn dns_probe_plaintext_allowed(
        &self,
        require_physical: bool,
        expected_network: i64,
    ) -> Result<bool, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "dnsProbePlaintextAllowed";
        handled(&env, name, || {
            env.call_method(
                self.context.vpn_service.as_obj(),
                name,
                "(ZJ)Z",
                &[
                    JValue::Bool(require_physical.into()),
                    JValue::Long(expected_network),
                ],
            )
            .and_then(|value| value.z())
            .map_err(|error| Error::CallMethod(name, error))
        })
    }

    pub fn own_dns_socket(&self, epoch: i64, token: i64, fd: Option<RawFd>) -> Result<bool, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "ownSystemDnsSocket";
        handled(&env, name, || {
            env.call_method(
                self.context.vpn_service.as_obj(),
                name,
                "(JJI)Z",
                &[
                    JValue::Long(epoch),
                    JValue::Long(token),
                    JValue::Int(fd.unwrap_or(-1)),
                ],
            )
            .and_then(|value| value.z())
            .map_err(|e| Error::CallMethod(name, e))
        })
    }
    pub fn system_dns_failure(&self) -> Result<i64, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "systemDnsFailureToken";
        handled(&env, name, || {
            env.call_method(self.context.vpn_service.as_obj(), name, "()J", &[])
                .and_then(|value| value.j())
                .map_err(|error| Error::CallMethod(name, error))
        })
    }

    pub fn system_dns_call(&self, token: i64, fd: Option<i32>) -> Result<bool, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let (name, sig, args) = match fd {
            None => ("systemDnsCurrent", "(J)Z", vec![JValue::Long(token)]),
            Some(fd) => (
                "prepareSystemDns",
                "(IJ)I",
                vec![JValue::Int(fd), JValue::Long(token)],
            ),
        };
        handled(&env, name, || {
            let result = env
                .call_method(self.context.vpn_service.as_obj(), name, sig, &args)
                .map_err(|e| Error::CallMethod(name, e))?;
            match fd {
                None => result.z().map_err(|e| Error::CallMethod(name, e)),
                Some(_) => result
                    .i()
                    .map(|code| code == 0)
                    .map_err(|e| Error::CallMethod(name, e)),
            }
        })
    }
    pub fn new(context: AndroidContext) -> Self {
        Self { context }
    }

    pub fn capture_network(
        &self,
    ) -> std::sync::Arc<talpid_types::capture_network::CaptureNetworkFeed> {
        self.context.capture_network.clone()
    }

    pub fn capture_api_level(&self) -> Result<i32, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        handled(&env, "Build.VERSION.SDK_INT", || {
            env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")
                .and_then(|value| value.i())
                .map_err(|e| Error::CallMethod("Build.VERSION.SDK_INT", e))
        })
    }

    pub fn open_frontend(
        &self,
        generation: i64,
        config: &super::super::PartialConfig,
    ) -> Result<AppliedTun, Error> {
        let env = JnixEnv::from(
            self.context
                .jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );
        let (name, signature) = METHODS[0];
        handled(&env, name, || {
            let routes = string_array(&env, name, &config.routes)?;
            let excluded = string_array(&env, name, &config.excluded_packages)?;
            let dns = config.dns_servers.clone().into_java(&env);
            let result = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    signature,
                    &[
                        JValue::Long(generation),
                        JValue::Object(routes.as_obj()),
                        JValue::Object(excluded.as_obj()),
                        JValue::Object(dns.as_obj()),
                    ],
                )
                .and_then(|value| value.l())
                .map_err(|e| Error::CallMethod(name, e))?;
            let result = env.auto_local(result);
            let decoded = decode_descriptor(&env, result.as_obj())?;
            descriptor::take(
                &env,
                self.context.vpn_service.as_obj(),
                generation,
                decoded.raw,
            )
            .map(|fd| AppliedTun {
                fd,
                profile: decoded.profile,
                cause: decoded.cause,
            })
            .map_err(decode_error)
        })
    }

    pub fn open_secured_frontend(
        &self,
        generation: i64,
        config: crate::tun_provider::TunConfig,
    ) -> Result<AppliedTun, Error> {
        let env = JnixEnv::from(
            self.context
                .jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );
        let (name, signature) = METHODS[4];
        handled(&env, name, || {
            let config = VpnServiceConfig::new(config).into_java(&env);
            let result = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    signature,
                    &[JValue::Long(generation), JValue::Object(config.as_obj())],
                )
                .and_then(|v| v.l())
                .map_err(|e| Error::CallMethod(name, e))?;
            let result = env.auto_local(result);
            let decoded = decode_descriptor(&env, result.as_obj())?;
            descriptor::take(
                &env,
                self.context.vpn_service.as_obj(),
                generation,
                decoded.raw,
            )
            .map(|fd| AppliedTun {
                fd,
                profile: decoded.profile,
                cause: decoded.cause,
            })
            .map_err(decode_error)
        })
    }

    pub fn bind_frontend(&self, generation: i64, interface: &str) -> Result<bool, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let (name, signature) = METHODS[5];
        handled(&env, name, || {
            let interface = env
                .new_string(interface)
                .map_err(|e| Error::CallMethod(name, e))?;
            let interface = env.auto_local(JObject::from(interface));
            env.call_method(
                self.context.vpn_service.as_obj(),
                name,
                signature,
                &[JValue::Long(generation), JValue::Object(interface.as_obj())],
            )
            .and_then(|v| v.z())
            .map_err(|e| Error::CallMethod(name, e))
        })
    }

    pub fn handover_frontend(
        &self,
        predecessor: i64,
        generation: i64,
        config: FrontendHandoverConfig<'_>,
    ) -> FrontendHandoverResult {
        let call = || -> Result<(Result<AppliedTun, Error>, bool), Error> {
            let env = JnixEnv::from(
                self.context
                    .jvm
                    .attach_current_thread_as_daemon()
                    .map_err(Error::AttachJvmToThread)?,
            );
            let (name, signature) = METHODS[match &config {
                FrontendHandoverConfig::Partial(_) => 6,
                FrontendHandoverConfig::Secured(_) => 7,
            }];
            handled(&env, name, || {
                let (argument, excluded, dns) = match config {
                    FrontendHandoverConfig::Partial(config) => (
                        string_array(&env, name, &config.routes)?,
                        Some(string_array(&env, name, &config.excluded_packages)?),
                        Some(config.dns_servers.clone().into_java(&env)),
                    ),
                    FrontendHandoverConfig::Secured(config) => {
                        (VpnServiceConfig::new(config).into_java(&env), None, None)
                    }
                };
                let mut arguments = vec![
                    JValue::Long(predecessor),
                    JValue::Long(generation),
                    JValue::Object(argument.as_obj()),
                ];
                if let Some(excluded) = &excluded {
                    arguments.push(JValue::Object(excluded.as_obj()));
                }
                if let Some(dns) = &dns {
                    arguments.push(JValue::Object(dns.as_obj()));
                }
                let result = env
                    .call_method(
                        self.context.vpn_service.as_obj(),
                        name,
                        signature,
                        &arguments,
                    )
                    .and_then(|v| v.l())
                    .map_err(|e| Error::CallMethod(name, e))?;
                let result = env.auto_local(result);
                descriptor::handover(
                    &env,
                    self.context.vpn_service.as_obj(),
                    generation,
                    result.as_obj(),
                    |result| decode_descriptor(&env, result),
                    decode_error,
                )
            })
        };
        match call() {
            Ok((descriptor, predecessor_retained)) => FrontendHandoverResult {
                descriptor,
                predecessor_retained,
            },
            Err(error) => FrontendHandoverResult {
                descriptor: Err(error),
                predecessor_retained: false,
            },
        }
    }

    pub fn finish_frontend(&self, generation: i64) -> Result<(), Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let (name, signature) = METHODS[1];
        handled(&env, name, || {
            env.call_method(
                self.context.vpn_service.as_obj(),
                name,
                signature,
                &[JValue::Long(generation)],
            )
            .map_err(|e| Error::CallMethod(name, e))?;
            Ok(())
        })
    }

    pub fn frontend_active(&self) -> Result<bool, Error> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let (name, signature) = METHODS[2];
        handled(&env, name, || {
            env.call_method(self.context.vpn_service.as_obj(), name, signature, &[])
                .and_then(|v| v.z())
                .map_err(|e| Error::CallMethod(name, e))
        })
    }

    pub fn prepare(
        &self,
        fd: RawFd,
        network_handle: i64,
        sequence: i64,
        needs_wifi_name: bool,
    ) -> Result<(), PrepareError> {
        let env = self
            .context
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(|e| PrepareError::Platform(Error::AttachJvmToThread(e)))?;
        let (name, signature) = METHODS[3];
        handled(&env, name, || {
            let code = env
                .call_method(
                    self.context.vpn_service.as_obj(),
                    name,
                    signature,
                    &[
                        JValue::Int(fd),
                        JValue::Long(network_handle),
                        JValue::Long(sequence),
                        JValue::Bool(needs_wifi_name.into()),
                    ],
                )
                .and_then(|v| v.i())
                .map_err(|e| PrepareError::Platform(Error::CallMethod(name, e)))?;
            match code {
                0 => Ok(()),
                1 => Err(PrepareError::Stale),
                2 => Err(PrepareError::ProtectFailed),
                3 => Err(PrepareError::BindFailed),
                4 => Err(PrepareError::Inactive),
                _ => Err(PrepareError::InvalidResult),
            }
        })
    }
}
