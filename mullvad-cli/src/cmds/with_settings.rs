//! What the service says, together with the settings that it says it about.

/// Each question has its own answer, and the settings can change between two of them. The service
/// uses new ones before it answers anything else. So an answer belongs to the settings if they are
/// the same before and after it. An event can't tell that: it comes on another way, and can still be
/// missing.
pub(super) async fn with_settings<C, S: PartialEq, T, E>(
    service: &mut C,
    settings: impl AsyncFn(&mut C) -> Result<S, E>,
    question: impl AsyncFn(&mut C) -> Result<T, E>,
) -> Result<(S, T), E> {
    let mut before = settings(service).await?;
    loop {
        let answer = question(service).await?;
        let after = settings(service).await?;
        if after == before {
            return Ok((after, answer));
        }
        before = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings as a number, and how many questions come before each change.
    struct Service {
        settings: u32,
        changes: Vec<u32>,
    }

    impl Service {
        fn next(&mut self) -> u32 {
            match self.changes.last_mut() {
                Some(0) => {
                    self.changes.pop();
                    self.settings += 1;
                }
                Some(questions) => *questions -= 1,
                None => {}
            }
            self.settings
        }
    }

    #[tokio::test]
    async fn an_answer_is_never_about_other_settings() {
        for first in 0..6 {
            for second in 0..6 {
                let mut service = Service {
                    settings: 1,
                    changes: vec![second, first],
                };
                let ask = async |service: &mut Service| Ok::<_, ()>(service.next());
                let (settings, about) = with_settings(&mut service, ask, ask).await.unwrap();
                assert_eq!(settings, about, "changes after {first} and {second}");
            }
        }
    }

    #[tokio::test]
    async fn an_error_ends_it() {
        let works = async |_: &mut ()| Ok(1);
        let fails = async |_: &mut ()| Err::<u32, _>("gone");
        let result = with_settings(&mut (), works, fails).await;
        assert_eq!(result, Err("gone"));
        let result = with_settings(&mut (), fails, works).await;
        assert_eq!(result, Err("gone"));
    }
}
