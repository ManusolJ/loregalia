use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;

const SWEEP_ABOVE: usize = 1_024;
const MOST_CLIENTS: usize = 50_000;
const HOME_NETWORK_BITS: u32 = 64;

pub struct RateLimiter {
    limit: u32,
    window_seconds: i64,
    clients: Mutex<Clients>,
}

#[derive(Default)]
struct Clients {
    windows: HashMap<IpAddr, Window>,
    swept_at: i64,
}

fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(address) => {
            let prefix = u128::from(address) & (u128::MAX << (128 - HOME_NETWORK_BITS));
            IpAddr::V6(Ipv6Addr::from(prefix))
        }
        address => address,
    }
}

struct Window {
    started_at: i64,
    count: u32,
}

impl Clients {
    fn sweep(&mut self, now: i64, window_seconds: i64) {
        if self.windows.len() > SWEEP_ABOVE && now != self.swept_at {
            self.swept_at = now;
            self.windows
                .retain(|_, window| now.saturating_sub(window.started_at) < window_seconds);
        }
        if self.windows.len() >= MOST_CLIENTS {
            self.windows.clear();
        }
    }
}

impl RateLimiter {
    pub fn new(limit: u32, window_seconds: i64) -> Self {
        Self {
            limit,
            window_seconds,
            clients: Mutex::new(Clients::default()),
        }
    }

    pub fn check(&self, client: IpAddr, now: i64) -> bool {
        let mut clients = self
            .clients
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        clients.sweep(now, self.window_seconds);

        let window = clients.windows.entry(network(client)).or_insert(Window {
            started_at: now,
            count: 0,
        });

        if now < window.started_at || now.saturating_sub(window.started_at) >= self.window_seconds {
            window.started_at = now;
            window.count = 0;
        }

        if window.count >= self.limit {
            return false;
        }

        window.count += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::RateLimiter;
    use std::net::{IpAddr, Ipv4Addr};

    fn client(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
    }

    #[test]
    fn a_client_can_spend_the_whole_limit() {
        let limiter = RateLimiter::new(3, 60);

        assert!(limiter.check(client(1), 100));
        assert!(limiter.check(client(1), 101));
        assert!(limiter.check(client(1), 102));
        assert!(!limiter.check(client(1), 103));
    }

    #[test]
    fn the_window_refills_after_it_expires() {
        let limiter = RateLimiter::new(1, 60);
        assert!(limiter.check(client(1), 100));
        assert!(!limiter.check(client(1), 101));

        assert!(limiter.check(client(1), 160));
    }

    #[test]
    fn clients_do_not_share_a_budget() {
        let limiter = RateLimiter::new(1, 60);
        assert!(limiter.check(client(1), 100));
        assert!(!limiter.check(client(1), 101));
        assert!(limiter.check(client(2), 101));
    }

    #[test]
    fn a_clock_that_moves_backwards_resets_the_window() {
        let limiter = RateLimiter::new(1, 60);
        assert!(limiter.check(client(1), 100));
        assert!(!limiter.check(client(1), 101));

        assert!(limiter.check(client(1), 50));
    }

    #[test]
    fn one_ipv6_home_network_shares_a_budget() {
        let limiter = RateLimiter::new(1, 60);
        let address = |text: &str| text.parse::<IpAddr>().unwrap();

        assert!(limiter.check(address("2001:db8:1:2::1"), 100));
        assert!(!limiter.check(address("2001:db8:1:2:ffff::9"), 101));
        assert!(limiter.check(address("2001:db8:1:3::1"), 101));
    }

    #[test]
    fn an_ipv4_address_written_as_ipv6_is_the_same_client() {
        let limiter = RateLimiter::new(1, 60);

        assert!(limiter.check(client(1), 100));
        assert!(!limiter.check("::ffff:127.0.0.1".parse().unwrap(), 101));
        assert!(limiter.check("::ffff:127.0.0.2".parse().unwrap(), 101));
    }

    #[test]
    fn the_number_of_tracked_clients_is_bounded() {
        let limiter = RateLimiter::new(1, 60);
        for number in 0..(super::MOST_CLIENTS as u32 + 10) {
            limiter.check(IpAddr::V4(Ipv4Addr::from(number)), 100);
        }

        assert!(limiter.clients.lock().unwrap().windows.len() <= super::MOST_CLIENTS);
    }
}
