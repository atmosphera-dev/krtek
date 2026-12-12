//! Rust wrapper around Android connectivity listener

use futures::channel::mpsc::UnboundedSender;
use jnix::{
    FromJava, JnixEnv,
    jni::{
        self, JNIEnv, JavaVM,
        objects::{GlobalRef, JObject, JValue},
    },
};
use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
};
use talpid_error::ErrorExt;
use talpid_types::{android::AndroidContext, net::Connectivity};

/// Error related to Android connectivity monitor
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// Failed to attach Java VM to tunnel thread
    #[error("Failed to attach Java VM to tunnel thread")]
    AttachJvmToThread(#[source] jni::errors::Error),

    /// Failed to call Java method
    #[error("Failed to call Java method {0}.{1}")]
    CallMethod(&'static str, &'static str, #[source] jni::errors::Error),

    /// Failed to create global reference to Java object
    #[error("Failed to create global reference to Java object")]
    CreateGlobalRef(#[source] jni::errors::Error),

    /// Failed to find method
    #[error("Failed to find {0}.{1} method")]
    FindMethod(&'static str, &'static str, #[source] jni::errors::Error),

    /// Method returned invalid result
    #[error("Received an invalid result from {0}.{1}: {2}")]
    InvalidMethodResult(&'static str, &'static str, String),
}

/// Android connectivity listener
#[derive(Clone)]
pub struct ConnectivityListener {
    jvm: Arc<JavaVM>,
    android_listener: GlobalRef,
}

static CONNECTIVITY_TX: Mutex<Option<UnboundedSender<Connectivity>>> = Mutex::new(None);

impl ConnectivityListener {
    /// Create a new connectivity listener
    pub fn new(android_context: AndroidContext) -> Result<Self, Error> {
        let env = JnixEnv::from(
            android_context
                .jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );

        let result = env
            .call_method(
                android_context.vpn_service.as_obj(),
                "getConnectivityListener",
                "()Lnet/mullvad/talpid/ConnectivityListener;",
                &[],
            )
            .map_err(|cause| {
                Error::CallMethod("MullvadVpnService", "getConnectivityListener", cause)
            })?;

        let android_listener = match result {
            JValue::Object(object) => env.new_global_ref(object).map_err(Error::CreateGlobalRef)?,
            value => {
                return Err(Error::InvalidMethodResult(
                    "MullvadVpnService",
                    "getConnectivityListener",
                    format!("{value:?}"),
                ));
            }
        };

        Ok(ConnectivityListener {
            jvm: android_context.jvm,
            android_listener,
        })
    }

    /// Register a channel that receives changes about the offline state.
    ///
    /// # Note
    ///
    /// The listener is shared by all instances of the struct.
    pub fn set_connectivity_listener(&mut self, sender: UnboundedSender<Connectivity>) {
        *CONNECTIVITY_TX.lock().unwrap() = Some(sender);
    }

    /// Return the current offline/connectivity state
    pub fn connectivity(&self) -> Connectivity {
        self.get_is_connected().unwrap_or_else(|error| {
            log::error!(
                "{}",
                error.display_chain_with_msg("Failed to check connectivity status")
            );
            Connectivity::PresumeOnline
        })
    }

    fn get_is_connected(&self) -> Result<Connectivity, Error> {
        let env = JnixEnv::from(
            self.jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );

        let is_connected = env.call_method(
            self.android_listener.as_obj(),
            "isConnected",
            "()Lnet/mullvad/talpid/model/Connectivity;",
            &[],
        );

        let is_connected = match is_connected {
            Ok(JValue::Object(object)) => object,
            value => {
                return Err(Error::InvalidMethodResult(
                    "ConnectivityListener",
                    "isConnected",
                    format!("{value:?}"),
                ));
            }
        };

        Ok(Connectivity::from_java(&env, is_connected))
    }

    /// Return the current DNS servers according to Android
    pub fn current_dns_servers(&self) -> Result<Vec<IpAddr>, Error> {
        let env = JnixEnv::from(
            self.jvm
                .attach_current_thread_as_daemon()
                .map_err(Error::AttachJvmToThread)?,
        );

        let current_dns_servers = env.call_method(
            self.android_listener.as_obj(),
            "getCurrentDnsServers",
            "()Ljava/util/ArrayList;",
            &[],
        );

        match current_dns_servers {
            Ok(JValue::Object(jaddrs)) => Ok(Vec::from_java(&env, jaddrs)),
            value => Err(Error::InvalidMethodResult(
                "ConnectivityListener",
                "getCurrentDnsServers",
                format!("{value:?}"),
            )),
        }
    }

    /// A live VPN default with a matching resolver cache, or zero when absent.
    pub fn current_vpn_dns_handle(&self) -> Result<i64, Error> {
        let env = self
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "currentVpnDnsHandle";
        env.call_method(self.android_listener.as_obj(), name, "()J", &[])
            .and_then(|value| value.j())
            .map_err(|err| {
                Error::InvalidMethodResult("ConnectivityListener", name, err.to_string())
            })
    }

    /// Return the current attested GeoIP default network and its kernel interface.
    pub fn current_geoip_interface(&self, vpn: bool) -> Result<Option<(i64, u32)>, Error> {
        let env = self
            .jvm
            .attach_current_thread_as_daemon()
            .map_err(Error::AttachJvmToThread)?;
        let name = "currentGeoIpInterface";
        let invalid = |cause: jni::errors::Error| {
            Error::InvalidMethodResult("ConnectivityListener", name, cause.to_string())
        };
        let array = env.auto_local(
            env.call_method(
                self.android_listener.as_obj(),
                name,
                "(Z)[J",
                &[JValue::Bool(vpn.into())],
            )
            .and_then(|value| value.l())
            .map_err(invalid)?,
        );
        let array = array.as_obj().into_inner();
        match env.get_array_length(array).map_err(invalid)? {
            0 => Ok(None),
            2 => {
                let mut values = [0; 2];
                env.get_long_array_region(array, 0, &mut values)
                    .map_err(invalid)?;
                match u32::try_from(values[1]) {
                    Ok(index) if values[0] > 0 && index != 0 => Ok(Some((values[0], index))),
                    _ => Err(Error::InvalidMethodResult(
                        "ConnectivityListener",
                        name,
                        "invalid route".into(),
                    )),
                }
            }
            _ => Err(Error::InvalidMethodResult(
                "ConnectivityListener",
                name,
                "invalid route size".into(),
            )),
        }
    }
}

/// Entry point for Android Java code to notify the connectivity status.
#[unsafe(no_mangle)]
pub extern "system" fn Java_net_mullvad_talpid_ConnectivityListener_notifyConnectivityChange(
    env: JNIEnv<'_>,
    _obj: JObject<'_>,
    connectivity: JObject<'_>,
) {
    let Some(tx) = &*CONNECTIVITY_TX.lock().unwrap() else {
        // No sender has been registered
        log::trace!("Received connectivity notification wíth no channel");
        return;
    };

    let env = JnixEnv::from(env);
    let connectivity: Connectivity = FromJava::from_java(&env, connectivity);

    if tx.unbounded_send(connectivity).is_err() {
        log::warn!("Failed to send offline change event");
    }
}
