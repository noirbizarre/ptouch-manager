//! Brother P-touch printers on USB. The printer protocol is `ptouch-core`'s.

use std::path::Path;

use ptouch_core::device::{self, BROTHER_VENDOR_ID, DeviceFlags};
use ptouch_core::transport::UsbLocation;
use ptouch_core::{PrinterInfo, PtouchDevice, PtouchError};
use rusb::{Context, Device, HotplugBuilder, UsbContext};

use super::{Backend, Details, Found, Link, PrinterId, Problem, Tape};

pub(crate) struct Usb;

impl Backend for Usb {
    fn scan(&self) -> Result<Vec<Found>, Problem> {
        let devices = Context::new()
            .and_then(|context| context.devices())
            .map_err(usb_problem)?;
        Ok(devices
            .iter()
            .filter_map(|device| identify(&device))
            .collect())
    }

    fn query(&self, link: &Link) -> Result<Details, Problem> {
        let Link::Usb { bus, address } = *link;
        let mut printer = PtouchDevice::open_at(UsbLocation { bus, address }).map_err(problem)?;
        let info = printer.query_info().map_err(problem);
        // Release the interface whatever the reply, so others can use it.
        let _ = printer.close();
        details(info?)
    }

    fn watch(&self, changed: Box<dyn Fn() + Send>) {
        if !rusb::has_hotplug() {
            return;
        }
        // Without a watcher the Refresh button still works, so a failure to
        // start one is not reported.
        std::thread::spawn(move || -> rusb::Result<()> {
            let context = Context::new()?;
            let _registration = HotplugBuilder::new()
                .vendor_id(BROTHER_VENDOR_ID)
                .register(&context, Box::new(Watcher(changed)))?;
            loop {
                context.handle_events(None)?;
            }
        });
    }
}

struct Watcher(Box<dyn Fn() + Send>);

impl rusb::Hotplug<Context> for Watcher {
    fn device_arrived(&mut self, _: Device<Context>) {
        (self.0)();
    }

    fn device_left(&mut self, _: Device<Context>) {
        (self.0)();
    }
}

/// Describe a device from what the kernel already knows, without opening it.
fn identify(device: &Device<Context>) -> Option<Found> {
    let descriptor = device.device_descriptor().ok()?;
    if descriptor.vendor_id() != BROTHER_VENDOR_ID {
        return None;
    }
    let ports: Vec<String> = device
        .port_numbers()
        .ok()?
        .iter()
        .map(u8::to_string)
        .collect();
    let port = format!("{}-{}", device.bus_number(), ports.join("."));
    let sysfs = Path::new("/sys/bus/usb/devices").join(&port);
    let attribute = |name: &str| {
        std::fs::read_to_string(sysfs.join(name))
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let product_id = descriptor.product_id();
    let (model, blocked) = classify(product_id, attribute("product"))?;
    let serial = attribute("serial");
    Some(Found {
        // The port tells apart printers that report no serial number.
        id: PrinterId(serial.clone().unwrap_or_else(|| format!("usb-{port}"))),
        model,
        serial,
        link: Link::Usb {
            bus: device.bus_number(),
            address: device.address(),
        },
        blocked,
    })
}

/// Name a Brother device and tell whether it can be used. `None` for a device
/// that is not a label printer: Brother makes many other printers and scanners.
fn classify(product_id: u16, product: Option<String>) -> Option<(String, Option<Problem>)> {
    let unsupported = || Problem::Unsupported {
        usb_id: format!("{BROTHER_VENDOR_ID:04x}:{product_id:04x}"),
    };
    let Some(info) = device::find_device(BROTHER_VENDOR_ID, product_id) else {
        let model = product.filter(|name| name.starts_with("PT-"))?;
        return Some((model, Some(unsupported())));
    };
    let blocked = if info.flags.contains(DeviceFlags::PLITE) {
        Some(Problem::EditorLite)
    } else if info.flags.contains(DeviceFlags::UNSUP_RASTER) {
        Some(unsupported())
    } else {
        None
    };
    Some((info.name.to_owned(), blocked))
}

fn details(info: PrinterInfo) -> Result<Details, Problem> {
    // A silent PT-E550W has no status, and its tape is then unknown.
    let Some(status) = info.status else {
        return Ok(Details::default());
    };
    if status.has_error() {
        return Err(Problem::Reported {
            message: status.error_description(),
        });
    }
    let tape = (status.media_width != 0).then(|| Tape {
        width_mm: status.media_width,
        kind: status.media_type_name().to_owned(),
    });
    Ok(Details { tape })
}

fn usb_problem(error: rusb::Error) -> Problem {
    match error {
        rusb::Error::Access => Problem::AccessDenied,
        rusb::Error::Busy => Problem::Busy,
        rusb::Error::NoDevice => Problem::Disconnected,
        rusb::Error::Timeout => Problem::NoReply,
        other => Problem::Usb {
            message: other.to_string(),
        },
    }
}

fn problem(error: PtouchError) -> Problem {
    match error {
        PtouchError::UsbConnection { source, .. } | PtouchError::UsbError(source) => {
            usb_problem(source)
        }
        PtouchError::DeviceNotFound => Problem::Disconnected,
        PtouchError::Timeout => Problem::NoReply,
        PtouchError::PLiteMode(_) => Problem::EditorLite,
        other => Problem::Usb {
            message: other.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use ptouch_core::PrinterStatus;
    use rstest::rstest;

    use super::*;

    /// The reply of a printer with these bytes set in an otherwise empty status.
    fn info(bytes: &[(usize, u8)]) -> PrinterInfo {
        let mut packet = [0; 32];
        for &(index, value) in bytes {
            packet[index] = value;
        }
        PrinterInfo {
            model_name: "PT-E560BT",
            dpi: 180,
            raster_width_px: 128,
            flags: DeviceFlags::NONE,
            supports_chain: false,
            supports_precut: false,
            status: PrinterStatus::from_bytes(&packet),
            tape_width_px: None,
            tape: None,
        }
    }

    #[test]
    fn the_installed_tape_is_read_from_the_status() {
        // Byte 10 is the width in millimetres, byte 11 the media type.
        let tape = details(info(&[(10, 12), (11, 0x01)]))
            .expect("a healthy printer")
            .tape
            .expect("a tape");

        assert_eq!(tape.width_mm, 12);
        assert!(!tape.kind.is_empty());
    }

    #[test]
    fn a_printer_without_a_cassette_reports_no_tape() {
        assert_eq!(details(info(&[])), Ok(Details::default()));
    }

    #[test]
    fn a_silent_printer_reports_no_tape() {
        let silent = PrinterInfo {
            status: None,
            ..info(&[])
        };

        assert_eq!(details(silent), Ok(Details::default()));
    }

    #[test]
    fn an_error_bit_becomes_the_problem_the_printer_reports() {
        // Bit 0 of byte 8 means that there is no media.
        assert_eq!(
            details(info(&[(8, 0x01)])),
            Err(Problem::Reported {
                message: "No media".into()
            })
        );
    }

    #[rstest]
    #[case::a_supported_model(0x2203, None, Some(("PT-E560BT", None)))]
    #[case::a_model_in_editor_lite_mode(
        0x2064,
        None,
        Some(("PT-P700 (PLite Mode)", Some("Editor Lite mode")))
    )]
    #[case::an_unknown_label_printer(0x2fff, Some("PT-X1"), Some(("PT-X1", Some("Not supported"))))]
    #[case::another_brother_device(0x0042, Some("HL-L2350DW"), None)]
    fn a_brother_device_is_classified(
        #[case] product_id: u16,
        #[case] product: Option<&str>,
        #[case] expected: Option<(&str, Option<&str>)>,
    ) {
        let found = classify(product_id, product.map(str::to_owned));

        let found = found
            .as_ref()
            .map(|(model, problem)| (model.as_str(), problem.as_ref().map(Problem::summary)));
        assert_eq!(found, expected);
    }

    #[rstest]
    #[case::no_permission(rusb::Error::Access, Problem::AccessDenied)]
    #[case::claimed_elsewhere(rusb::Error::Busy, Problem::Busy)]
    #[case::unplugged(rusb::Error::NoDevice, Problem::Disconnected)]
    #[case::silent(rusb::Error::Timeout, Problem::NoReply)]
    fn a_usb_error_becomes_an_actionable_problem(
        #[case] error: rusb::Error,
        #[case] expected: Problem,
    ) {
        assert_eq!(problem(PtouchError::UsbError(error)), expected);
    }

    #[test]
    fn the_udev_rule_grants_access_to_every_usable_model() {
        let rules = include_str!("../../data/70-ptouch-manager.rules");
        let unusable = DeviceFlags::PLITE | DeviceFlags::UNSUP_RASTER;

        for info in device::supported_devices() {
            if info.flags.intersects(unusable) {
                continue;
            }
            let id = format!("ATTR{{idProduct}}==\"{:04x}\"", info.pid);
            assert!(
                rules
                    .lines()
                    .any(|line| line.contains(&id) && line.contains("TAG+=\"uaccess\"")),
                "no rule for {} ({:04x})",
                info.name,
                info.pid
            );
        }
    }
}
