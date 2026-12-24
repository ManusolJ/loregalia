use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

use interprocess::local_socket::{
    GenericNamespaced, Listener, ListenerOptions, Name, Stream, prelude::*,
};
use loregalia_core::storage::APP_FOLDER;

const FOCUS_REQUEST: &str = "focus";
const LONGEST_REQUEST: u64 = 64;
const TRIES: usize = 10;
const TRY_AGAIN_AFTER: Duration = Duration::from_millis(100);

pub enum Instance {
    Primary(Listener),
    Secondary,
    Unreachable,
}

pub fn instance_name(user: Option<&str>) -> String {
    let user: String = user
        .unwrap_or_default()
        .trim()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter.to_string()
            } else {
                format!("_{:x}", u32::from(letter))
            }
        })
        .collect();

    if user.is_empty() {
        format!("{APP_FOLDER}.instance")
    } else {
        format!("{APP_FOLDER}.{user}.instance")
    }
}

pub fn current_instance_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok();

    instance_name(user.as_deref())
}

fn socket_name(name: &str) -> io::Result<Name<'_>> {
    name.to_ns_name::<GenericNamespaced>()
}

pub fn claim(name: &str) -> io::Result<Instance> {
    if request_focus(name).is_ok() {
        return Ok(Instance::Secondary);
    }

    match ListenerOptions::new()
        .name(socket_name(name)?)
        .create_sync()
    {
        Ok(listener) => Ok(Instance::Primary(listener)),
        Err(error) if is_taken(&error) => Ok(reach_the_other(name)),
        Err(error) => Err(error),
    }
}

fn is_taken(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::AddrInUse | io::ErrorKind::PermissionDenied
    )
}

fn reach_the_other(name: &str) -> Instance {
    for _ in 0..TRIES {
        std::thread::sleep(TRY_AGAIN_AFTER);
        if request_focus(name).is_ok() {
            return Instance::Secondary;
        }
    }

    Instance::Unreachable
}

fn request_focus(name: &str) -> io::Result<()> {
    let mut stream = Stream::connect(socket_name(name)?)?;
    stream.write_all(format!("{FOCUS_REQUEST}\n").as_bytes())?;
    stream.flush()
}

pub fn wait_for_focus_request(listener: &Listener) -> io::Result<bool> {
    let connection = BufReader::new(listener.accept()?);
    let mut line = Vec::new();
    let read = connection
        .take(LONGEST_REQUEST)
        .read_until(b'\n', &mut line);

    Ok(read.is_ok() && line.trim_ascii() == FOCUS_REQUEST.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::{Instance, claim, instance_name, is_taken, socket_name, wait_for_focus_request};
    use interprocess::local_socket::{ListenerOptions, prelude::*};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_name(label: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        format!("loregalia-test-{label}-{}-{nanos}", std::process::id())
    }

    #[test]
    fn the_name_is_per_user_and_safe_for_a_pipe() {
        assert_eq!(instance_name(Some("Manu")), "loregalia.Manu.instance");
        assert_eq!(
            instance_name(Some("Ana María\\x")),
            "loregalia.Ana_20Mar_eda_5cx.instance"
        );
        assert_eq!(instance_name(None), "loregalia.instance");
        assert_eq!(instance_name(Some("  ")), "loregalia.instance");
    }

    #[test]
    fn a_name_that_is_in_use_is_recognised_on_this_system() {
        let name = unique_name("taken");
        let _first = claim(&name).unwrap();

        let second = ListenerOptions::new()
            .name(socket_name(&name).unwrap())
            .create_sync();

        assert!(is_taken(&second.err().unwrap()));
    }

    #[test]
    fn a_request_that_is_not_text_is_ignored() {
        use std::io::Write;
        let name = unique_name("noise");
        let Instance::Primary(listener) = claim(&name).unwrap() else {
            panic!("the first launch should be primary");
        };
        let waiter = std::thread::spawn(move || wait_for_focus_request(&listener));
        let mut stream = super::Stream::connect(socket_name(&name).unwrap()).unwrap();
        stream.write_all(&[0xff, 0xfe, b'\n']).unwrap();

        assert!(!waiter.join().unwrap().unwrap());
    }

    #[test]
    fn the_first_launch_is_primary() {
        let name = unique_name("first");

        assert!(matches!(claim(&name).unwrap(), Instance::Primary(_)));
    }

    #[test]
    fn a_second_launch_asks_the_first_to_take_focus() {
        let name = unique_name("second");
        let Instance::Primary(listener) = claim(&name).unwrap() else {
            panic!("the first launch should be primary");
        };
        let waiter = std::thread::spawn(move || wait_for_focus_request(&listener));

        let second = claim(&name).unwrap();

        assert!(matches!(second, Instance::Secondary));
        assert!(waiter.join().unwrap().unwrap());
    }

    #[test]
    fn a_closed_first_launch_lets_the_next_one_be_primary() {
        let name = unique_name("closed");
        let first = claim(&name).unwrap();
        assert!(matches!(first, Instance::Primary(_)));
        drop(first);

        assert!(matches!(claim(&name).unwrap(), Instance::Primary(_)));
    }
}
