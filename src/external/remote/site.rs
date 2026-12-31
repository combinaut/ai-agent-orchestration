use std::io;
use webauthn_rs::prelude::Url;

pub(super) struct Site {
    pub(super) host: String,
    pub(super) origin: String,
    pub(super) login: Option<String>,
}

impl Site {
    pub(super) fn new(port: u16, serve: Option<(String, String)>) -> io::Result<Self> {
        let Some((host, login)) = serve else {
            return Ok(Self {
                host: format!("localhost:{port}"),
                origin: format!("http://localhost:{port}"),
                login: None,
            });
        };
        let origin = format!("https://{host}");
        let url = Url::parse(&origin).map_err(io::Error::other)?;
        if !host.ends_with(".ts.net")
            || host.split('.').count() != 4
            || url.host_str() != Some(&host)
            || login.trim().is_empty()
        {
            return Err(io::Error::other(
                "expected machine.tailnet.ts.net and a login",
            ));
        }
        Ok(Self {
            host,
            origin,
            login: Some(login),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_tailnet_names_are_accepted() {
        for (host, accepted) in [
            ("mac.example.ts.net", true),
            ("mac.example.org.uk", false),
            ("mac.example.ts.net.evil.org", false),
            ("example.ts.net", false),
            ("MAC.example.ts.net", false),
        ] {
            let site = Site::new(1, Some((host.into(), "owner@example.org".into())));
            assert_eq!(site.is_ok(), accepted, "{host}");
        }
    }
}
