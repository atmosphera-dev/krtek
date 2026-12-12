use jnix::jni::{
    JNIEnv, JavaVM,
    errors::Result as JniResult,
    objects::{GlobalRef, JObject, JValue},
};
use mullvad_daemon::settings::home_tunnel::{CredentialRef, Credentials, Unavailable, Vault};
use std::sync::Arc;
use zeroize::Zeroizing;

pub(super) struct AndroidVault {
    vm: Arc<JavaVM>,
    adapter: GlobalRef,
}

impl AndroidVault {
    pub(super) fn new(vm: Arc<JavaVM>, adapter: GlobalRef) -> Self {
        Self { vm, adapter }
    }

    fn call<T>(
        &self,
        operation: impl FnOnce(&JNIEnv<'_>) -> JniResult<T>,
    ) -> Result<T, Unavailable> {
        let env = self.vm.attach_current_thread().map_err(|_| Unavailable)?;
        env.push_local_frame(8).map_err(|_| Unavailable)?;
        let result = operation(&env);
        if result.is_err() {
            // Never describe exception text; expose only a fixed error to the daemon.
            let _ = env.exception_clear();
        }
        env.pop_local_frame(JObject::null())
            .map_err(|_| Unavailable)?;
        result.map_err(|_| Unavailable)
    }
}

impl Vault for AndroidVault {
    fn stage(
        &self,
        reference: CredentialRef,
        credentials: &Credentials,
    ) -> Result<(), Unavailable> {
        self.call(|env| {
            let id = env.new_string(label(reference))?;
            let secret = env.byte_array_from_slice(credentials.as_bytes())?;
            let result = env.call_method(
                self.adapter.as_obj(),
                "stage",
                "(Ljava/lang/String;[B)V",
                &[JValue::Object(id.into()), JValue::Object(secret.into())],
            );
            if result.is_err() {
                env.exception_clear()?;
            }
            env.set_byte_array_region(secret, 0, &[0; 65])?;
            result.map(|_| ())
        })
    }

    fn read(&self, reference: CredentialRef) -> Result<Credentials, Unavailable> {
        self.call(|env| {
            let id = env.new_string(label(reference))?;
            let returned = env
                .call_method(
                    self.adapter.as_obj(),
                    "read",
                    "(Ljava/lang/String;)[B",
                    &[JValue::Object(id.into())],
                )?
                .l()?;
            let bytes = Zeroizing::new(env.convert_byte_array(returned.into_inner())?);
            env.set_byte_array_region(returned.into_inner(), 0, &[0; 65])?;
            Ok(Credentials::decode(&bytes))
        })?
    }

    fn discard(&self, reference: CredentialRef) {
        let _ = self.call(|env| {
            let id = env.new_string(label(reference))?;
            env.call_method(
                self.adapter.as_obj(),
                "discard",
                "(Ljava/lang/String;)V",
                &[JValue::Object(id.into())],
            )?;
            Ok(())
        });
    }

    fn retire_profile(&self, profile: uuid::Uuid) -> Result<(), Unavailable> {
        self.call(|env| {
            let id = env.new_string(profile.to_string())?;
            env.call_method(
                self.adapter.as_obj(),
                "retireProfile",
                "(Ljava/lang/String;)V",
                &[JValue::Object(id.into())],
            )?;
            Ok(())
        })
    }
}

fn label(reference: CredentialRef) -> String {
    format!("{}/{}", reference.profile, reference.secret)
}
