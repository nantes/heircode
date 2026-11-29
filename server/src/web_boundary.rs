//! Until authentication, isolation and durable hosted settlement are integrated,
//! a regular build must not become internet-facing by changing its bind address.
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub fn local_bind_address(value: Option<&str>) -> Result<SocketAddr, &'static str> {
    let address = match value {
        Some(value) => value.parse::<SocketAddr>().map_err(|_| "MEOW_BIND_ADDR must be an IP address and port")?,
        None => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 3000),
    };
    if !address.ip().is_loopback() {
        return Err("Hosted access is not ready: authentication, player isolation and durable settlement must be integrated before a non-loopback bind");
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn regular_build_defaults_to_loopback() {
        assert_eq!(local_bind_address(None).unwrap().to_string(), "127.0.0.1:3000");
    }
    #[test] fn local_ports_and_ipv6_work() {
        assert_eq!(local_bind_address(Some("127.0.0.1:41231")).unwrap().port(), 41231);
        assert!(local_bind_address(Some("[::1]:3000")).is_ok());
    }
    #[test] fn wildcard_and_remote_binds_fail_closed() {
        for value in ["0.0.0.0:3000", "[::]:3000", "192.168.1.2:3000", "203.0.113.8:3000"] {
            assert!(local_bind_address(Some(value)).is_err());
        }
    }
    #[test] fn malformed_config_never_falls_back_to_wildcard() {
        for value in ["", "localhost:3000", "3000", "127.0.0.1:bad"] {
            assert!(local_bind_address(Some(value)).is_err());
        }
    }
}
