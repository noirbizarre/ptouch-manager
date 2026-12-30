//! Brother P-touch printers on USB. The printer protocol is `ptouch-core`'s.

use std::path::Path;

use ptouch_core::device::{self, BROTHER_VENDOR_ID, DeviceFlags};
use ptouch_core::protocol::{CutMode, JobOptions, PrintQuality};
use ptouch_core::transport::UsbLocation;
use ptouch_core::{PrintOutcome, PrinterInfo, PrinterStatus, PtouchDevice, PtouchError};
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::raster::bitmap_to_raster_lines;
use rusb::{Context, Device, HotplugBuilder, UsbContext};

use super::{
    Abilities, Backend, Cut, Details, Found, Job, Link, PrinterId, Problem, Support, Tape,
};

/// The smallest margin Brother documents at each end of a label, 2 mm at
/// 180 dpi.
const MINIMUM_MARGIN_DOTS: u16 = 14;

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

    fn print(&self, link: &Link, job: &Job, sending: &dyn Fn(u8)) -> Result<(), Problem> {
        let Link::Usb { bus, address } = *link;
        let mut printer = PtouchDevice::open_at(UsbLocation { bus, address }).map_err(problem)?;
        let result = send(&mut printer, job, sending);
        // Release the interface whatever happened, so others can use it.
        let _ = printer.close();
        result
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

/// Read the status again, so that a cassette changed since the preview is
/// noticed, then send each copy.
fn send(printer: &mut PtouchDevice, job: &Job, sending: &dyn Fn(u8)) -> Result<(), Problem> {
    printer.prepare_print(None).map_err(|error| match error {
        // What the printer says of itself, not a fault of the connection.
        PtouchError::StatusError(message) => Problem::Reported { message },
        other => problem(other),
    })?;
    check_tape(printer.status(), job.tape_mm)?;
    let flags = printer.flags();
    let media_type = printer.status().map_or(0, |status| status.media_type);
    check_settings(abilities(flags, media_type), job)?;
    let label = framed(flags, &job.label, job.high_resolution);
    let lines = bitmap_to_raster_lines(&label, printer.max_px());
    for copy in 1..=job.copies {
        sending(copy);
        match printer.print_raster_job_outcome(&lines, options(flags, job, copy == job.copies)) {
            Ok(PrintOutcome::Completed) => {}
            Ok(PrintOutcome::SubmittedUnconfirmed) | Err(PtouchError::CompletionUnknown) => {
                return Err(Problem::Unconfirmed);
            }
            Err(error) => {
                return Err(Problem::Interrupted {
                    message: error.to_string(),
                });
            }
        }
    }
    Ok(())
}

/// What a model can do with a tape, from the media type it reports.
fn abilities(flags: DeviceFlags, media_type: u8) -> Abilities {
    let host = flags.contains(DeviceFlags::HOST_CUT_MODE);
    let settable = host || flags.uses_tze_page_settings();
    let support = |model: bool, tape: bool| match (model, tape) {
        (false, _) => Support::Unsupported,
        (true, false) => Support::Unavailable,
        (true, true) => Support::Available,
    };
    Abilities {
        // Not on non-laminated, fabric or heat shrink tapes, says Brother.
        half_cut: support(settable, !matches!(media_type, 0x03 | 0x04 | 0x11 | 0x17)),
        no_cut: settable,
        // Only on laminated tape, says Brother.
        high_resolution: support(host, media_type == 0x01),
    }
}

/// Refuse before sending what the tape now in the printer does not allow.
fn check_settings(abilities: Abilities, job: &Job) -> Result<(), Problem> {
    let cut = job.copies == 1 && job.cut != Cut::None || abilities.cuts().contains(&job.cut);
    let quality = !job.high_resolution || abilities.high_resolution == Support::Available;
    if cut && quality {
        Ok(())
    } else {
        Err(Problem::TapeSettings)
    }
}

/// How to finish one copy. Copies are chained, so that the printer does not
/// feed and cut after each, except where a full cut can only be had that way.
fn options(flags: DeviceFlags, job: &Job, last: bool) -> JobOptions {
    let host = flags.contains(DeviceFlags::HOST_CUT_MODE);
    let mut options = JobOptions {
        chain_print: !last && (host || job.cut != Cut::Full),
        quality: if job.high_resolution {
            PrintQuality::HighRes
        } else {
            PrintQuality::Standard
        },
        // The printer doubles it in high resolution.
        trailing_margin_dots: host.then_some(MINIMUM_MARGIN_DOTS),
        ..JobOptions::default()
    };
    match job.cut {
        Cut::None if host => options.cut_mode = CutMode::NoCut,
        Cut::None => options.special_tape = true,
        // A label alone is sent as it always was: nothing lies between copies.
        _ if job.copies == 1 => {}
        Cut::Half if host => options.cut_mode = CutMode::HalfCutCoil,
        Cut::Half => options.half_cut = true,
        Cut::Full if host => options.cut_mode = CutMode::FullCutEach,
        Cut::Full | Cut::Strip => {}
    }
    options
}

fn check_tape(status: Option<&PrinterStatus>, label_mm: u8) -> Result<(), Problem> {
    // A silent PT-E550W has no status: ptouch-core has already refused it.
    match status.map(|status| status.media_width) {
        None | Some(0) => Err(Problem::NoTape),
        Some(installed_mm) if installed_mm != label_mm => Err(Problem::WrongTape {
            installed_mm,
            label_mm,
        }),
        Some(_) => Ok(()),
    }
}

/// The dots to send. A printer whose margin can be set adds that much tape
/// before the label and after it: where the label is blank for that long, the
/// margin replaces it, so that the label comes out at its length with
/// everything in its place.
fn framed(flags: DeviceFlags, label: &LabelBitmap, high_resolution: bool) -> LabelBitmap {
    if !flags.contains(DeviceFlags::HOST_CUT_MODE) {
        return label.clone();
    }
    // The same length of tape takes twice the columns in high resolution.
    let margin = u32::from(MINIMUM_MARGIN_DOTS) * if high_resolution { 2 } else { 1 };
    let width = label.width();
    // Too short to lose two margins: something has to be sent.
    if width <= 2 * margin {
        return label.clone();
    }
    let blank = |from: u32| {
        (from..from + margin).all(|x| (0..label.height()).all(|y| !label.get_pixel(x, y)))
    };
    let start = if blank(0) { margin } else { 0 };
    let end = if blank(width - margin) {
        width - margin
    } else {
        width
    };
    let mut trimmed = LabelBitmap::new(end - start, label.height());
    for y in 0..label.height() {
        for x in start..end {
            trimmed.set_pixel(x - start, y, label.get_pixel(x, y));
        }
    }
    trimmed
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
        printable_dots: info.tape_width_px.map_or(0, u32::from),
        dpi: info.dpi,
    });
    Ok(Details {
        abilities: abilities(info.flags, status.media_type),
        tape,
    })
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
        let reply = PrinterInfo {
            tape_width_px: Some(76),
            ..info(&[(10, 12), (11, 0x01)])
        };
        let tape = details(reply)
            .expect("a healthy printer")
            .tape
            .expect("a tape");

        assert_eq!(tape.width_mm, 12);
        assert_eq!((tape.printable_dots, tape.dpi), (76, 180));
        assert!(!tape.kind.is_empty());
    }

    #[test]
    fn a_printer_without_a_cassette_reports_no_tape() {
        assert_eq!(details(info(&[])).expect("healthy").tape, None);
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

    /// A label 100 dots long with dots printed at `columns`.
    fn label(columns: &[u32]) -> LabelBitmap {
        let mut label = LabelBitmap::new(100, 8);
        for &x in columns {
            label.set_pixel(x, 3, true);
        }
        label
    }

    #[rstest]
    #[case::both_ends_are_blank(&[50], 14, 72)]
    #[case::ink_just_inside_the_margins(&[14, 85], 14, 72)]
    #[case::ink_at_the_start_is_kept(&[13], 0, 86)]
    #[case::ink_at_the_end_is_kept(&[86], 14, 86)]
    #[case::ink_at_both_ends_is_kept(&[0, 99], 0, 100)]
    fn the_margins_replace_the_blank_ends(
        #[case] ink: &[u32],
        #[case] removed: u32,
        #[case] length: u32,
    ) {
        let sent = framed(DeviceFlags::HOST_CUT_MODE, &label(ink), false);

        assert_eq!((sent.width(), sent.height()), (length, 8));
        assert!(ink.iter().all(|x| sent.get_pixel(x - removed, 3)));
    }

    #[test]
    fn a_label_shorter_than_two_margins_is_sent_whole() {
        let sent = framed(DeviceFlags::HOST_CUT_MODE, &LabelBitmap::new(28, 8), false);

        assert_eq!(sent.width(), 28);
    }

    #[test]
    fn a_printer_without_a_settable_margin_gets_the_whole_label() {
        let sent = framed(DeviceFlags::NONE, &label(&[50]), false);

        assert_eq!(sent.width(), 100);
    }

    #[test]
    fn high_resolution_margins_take_twice_the_columns() {
        let sent = framed(DeviceFlags::HOST_CUT_MODE, &label(&[50]), true);

        assert_eq!(sent.width(), 100 - 4 * 14);
    }

    fn job(copies: u8, cut: Cut) -> Job {
        Job {
            tape_mm: 12,
            label: label(&[50]),
            high_resolution: false,
            copies,
            cut,
        }
    }

    /// The options of the first and of the last copy.
    fn pages(flags: DeviceFlags, cut: Cut) -> [(bool, CutMode, bool, bool); 2] {
        [false, true].map(|last| {
            let options = options(flags, &job(3, cut), last);
            (
                options.chain_print,
                options.cut_mode,
                options.half_cut,
                options.special_tape,
            )
        })
    }

    #[rstest]
    #[case::half(Cut::Half, CutMode::HalfCutCoil)]
    #[case::full(Cut::Full, CutMode::FullCutEach)]
    #[case::strip(Cut::Strip, CutMode::ContinuousStrip)]
    #[case::none(Cut::None, CutMode::NoCut)]
    fn a_host_cut_printer_chains_the_copies_in_the_chosen_mode(
        #[case] cut: Cut,
        #[case] mode: CutMode,
    ) {
        assert_eq!(
            pages(DeviceFlags::HOST_CUT_MODE, cut),
            [(true, mode, false, false), (false, mode, false, false)]
        );
    }

    #[rstest]
    #[case::full_cuts_need_a_page_each(Cut::Full, false, false, false)]
    #[case::strip(Cut::Strip, true, false, false)]
    #[case::half(Cut::Half, true, true, false)]
    #[case::none(Cut::None, true, false, true)]
    fn other_printers_are_asked_in_their_own_way(
        #[case] cut: Cut,
        #[case] chain: bool,
        #[case] half: bool,
        #[case] special: bool,
    ) {
        let [first, last] = pages(DeviceFlags::P710BT_RASTER, cut);

        assert_eq!(first, (chain, CutMode::ContinuousStrip, half, special));
        assert_eq!(last, (false, CutMode::ContinuousStrip, half, special));
    }

    #[test]
    fn a_single_label_is_cut_as_before_whatever_the_cut() {
        for cut in [Cut::Half, Cut::Full, Cut::Strip] {
            let options = options(DeviceFlags::HOST_CUT_MODE, &job(1, cut), true);

            assert_eq!(options.cut_mode, CutMode::ContinuousStrip);
            assert!(!options.chain_print && !options.half_cut);
        }
    }

    #[rstest]
    #[case::laminated(
        DeviceFlags::HOST_CUT_MODE,
        0x01,
        Support::Available,
        Support::Available
    )]
    #[case::non_laminated(
        DeviceFlags::HOST_CUT_MODE,
        0x03,
        Support::Unavailable,
        Support::Unavailable
    )]
    #[case::flexible(
        DeviceFlags::HOST_CUT_MODE,
        0x14,
        Support::Available,
        Support::Unavailable
    )]
    #[case::another_model(DeviceFlags::NONE, 0x01, Support::Unsupported, Support::Unsupported)]
    fn the_tape_limits_what_the_model_can_do(
        #[case] flags: DeviceFlags,
        #[case] media_type: u8,
        #[case] half_cut: Support,
        #[case] high_resolution: Support,
    ) {
        let abilities = abilities(flags, media_type);

        assert_eq!(
            (abilities.half_cut, abilities.high_resolution),
            (half_cut, high_resolution)
        );
    }

    #[test]
    fn settings_the_tape_refuses_are_not_sent() {
        let non_laminated = abilities(DeviceFlags::HOST_CUT_MODE, 0x03);
        let fine = Job {
            high_resolution: true,
            ..job(1, Cut::Full)
        };

        assert_eq!(
            check_settings(non_laminated, &fine),
            Err(Problem::TapeSettings)
        );
        assert_eq!(
            check_settings(non_laminated, &job(2, Cut::Half)),
            Err(Problem::TapeSettings)
        );
        // Nothing lies between copies of a single label.
        assert_eq!(check_settings(non_laminated, &job(1, Cut::Half)), Ok(()));
    }

    #[rstest]
    #[case::the_tape_of_the_label(12, Ok(()))]
    #[case::no_cassette(0, Err(Problem::NoTape))]
    #[case::another_tape(24, Err(Problem::WrongTape { installed_mm: 24, label_mm: 12 }))]
    fn the_tape_is_checked_before_sending(
        #[case] installed: u8,
        #[case] expected: Result<(), Problem>,
    ) {
        let status = info(&[(10, installed)]).status;

        assert_eq!(check_tape(status.as_ref(), 12), expected);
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
        let expected = expected.map(|(model, problem)| (model, problem.map(str::to_owned)));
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
