//! Build-time API origin resolution.

/// Origin serving the API, baked in when the crate is compiled.
///
/// Deployment builds may set `CADIOTHEKA_API_ORIGIN` to target another backend.
/// An empty value keeps API paths same-origin. Debug builds without the variable
/// keep the origin empty so requests go through Trunk's same-origin proxy. The
/// value must be an absolute origin without a trailing slash.
const API_ORIGIN: &str = match option_env!("CADIOTHEKA_API_ORIGIN") {
    Some(origin) => origin,
    None => {
        if cfg!(debug_assertions) {
            ""
        } else {
            "https://api.cadiotheka.com"
        }
    }
};

/// Returns the origin serving the API, or an empty string for same-origin
/// development and preview builds without a backend.
pub(crate) const fn api_origin() -> &'static str {
    API_ORIGIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_origin_is_empty_or_absolute_without_a_trailing_slash() {
        let origin = api_origin();
        assert!(
            origin.is_empty() || origin.starts_with("https://") || origin.starts_with("http://"),
            "{origin}"
        );
        assert!(!origin.ends_with('/'), "{origin}");
    }

    #[test]
    fn api_origin_uses_the_compile_time_override() {
        if let Some(origin) = option_env!("CADIOTHEKA_API_ORIGIN") {
            assert_eq!(api_origin(), origin);
        }
    }
}
