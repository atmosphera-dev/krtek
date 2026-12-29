use jnix::jni::{
    JNIEnv, JavaVM,
    errors::Result as JniResult,
    objects::{GlobalRef, JObject, JValue},
    sys::jbyteArray,
};
use mullvad_daemon::settings::home_tunnel::{
    CredentialRef, Credentials, KeyError, StoreError, Unavailable, Vault,
};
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
    fn stage(&self, reference: CredentialRef, credentials: &Credentials) -> Result<(), StoreError> {
        let stored = self.call(|env| {
            let id = env.new_string(reference.label())?;
            let secret = env.byte_array_from_slice(credentials.as_bytes())?;
            let result = env.call_method(
                self.adapter.as_obj(),
                "stage",
                "(Ljava/lang/String;[B)V",
                &[JValue::Object(id.into()), JValue::Object(secret.into())],
            );
            if result.is_err() {
                // The array cannot be wiped while an exception is pending.
                let _ = env.exception_clear();
            }
            wipe(env, secret)?;
            result.map(|_| ())
        });
        // Android's vault doesn't tell why.
        stored.map_err(|_| StoreError::NotWritable)
    }

    fn read(&self, reference: CredentialRef) -> Result<Credentials, KeyError> {
        let credentials = self.call(|env| {
            let id = env.new_string(reference.label())?;
            let returned = env
                .call_method(
                    self.adapter.as_obj(),
                    "read",
                    "(Ljava/lang/String;)[B",
                    &[JValue::Object(id.into())],
                )?
                .l()?;
            let bytes = env
                .convert_byte_array(returned.into_inner())
                .map(Zeroizing::new);
            wipe(env, returned.into_inner())?;
            Ok(Credentials::decode(&bytes?))
        });
        Ok(credentials.map_err(|_| KeyError::Unreadable)??)
    }

    fn discard(&self, reference: CredentialRef) {
        let _ = self.call(|env| {
            let id = env.new_string(reference.label())?;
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

    fn delete_unused(&self, is_used: &dyn Fn(CredentialRef) -> bool) -> Result<(), Unavailable> {
        let stored = self.call(|env| {
            let returned = env
                .call_method(self.adapter.as_obj(), "stored", "()Ljava/lang/String;", &[])?
                .l()?;
            Ok(String::from(env.get_string(returned.into())?))
        })?;
        let used = CredentialRef::used_labels(&stored, is_used)?;
        self.call(|env| {
            let used = env.new_string(used)?;
            env.call_method(
                self.adapter.as_obj(),
                "deleteAllExcept",
                "(Ljava/lang/String;)V",
                &[JValue::Object(used.into())],
            )?;
            Ok(())
        })
    }
}

/// Overwrite a whole Java array, whatever its length.
fn wipe(env: &JNIEnv<'_>, array: jbyteArray) -> JniResult<()> {
    let length = env.get_array_length(array)?;
    let zeros = vec![0; usize::try_from(length).unwrap_or_default()];
    env.set_byte_array_region(array, 0, &zeros)
}
