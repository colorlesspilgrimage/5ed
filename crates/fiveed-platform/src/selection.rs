//! Reads the Wayland selection on the event thread with a time limit.
//!
//! Another client supplies the data through a pipe. A client that never
//! writes or never closes its end would otherwise stall a paste forever.
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sctk::{
    data_device_manager::{
        DataDeviceManagerState,
        data_device::{DataDevice, DataDeviceHandler},
        data_offer::{DataOfferHandler, DragOffer},
        data_source::DataSourceHandler,
    },
    delegate_data_device, delegate_registry, delegate_seat,
    reexports::client::{
        Connection, EventQueue, QueueHandle,
        globals::registry_queue_init,
        protocol::{
            wl_data_device::WlDataDevice, wl_data_device_manager::DndAction,
            wl_data_source::WlDataSource, wl_seat::WlSeat, wl_surface::WlSurface,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState},
};
use std::{
    io::{self, ErrorKind, Read},
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

/// The reference editor drops selections larger than this.
pub const LIMIT: usize = 64 << 20;
/// Give up when the owner sends nothing for this long.
pub const IDLE: Duration = Duration::from_secs(1);
/// Give up on a slow transfer after this long, even while bytes arrive.
pub const TOTAL: Duration = Duration::from_secs(5);
const MIME: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

pub struct Reader {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
}

struct State {
    registry: RegistryState,
    seats: SeatState,
    manager: DataDeviceManagerState,
    devices: Vec<DataDevice>,
    latest: Option<WlDataDevice>,
    changes: u64,
}

impl Reader {
    pub fn new(conn: Connection) -> Result<Self, Box<dyn std::error::Error>> {
        let (globals, queue) = registry_queue_init::<State>(&conn)?;
        let qh = queue.handle();
        let manager = DataDeviceManagerState::bind(&globals, &qh)?;
        let seats = SeatState::new(&globals, &qh);
        let devices = seats
            .seats()
            .map(|s| manager.get_data_device(&qh, &s))
            .collect();
        Ok(Self {
            conn,
            queue,
            state: State {
                registry: RegistryState::new(&globals),
                seats,
                manager,
                devices,
                latest: None,
                changes: 0,
            },
        })
    }

    /// Count of selection announcements seen so far. Waits for the
    /// compositor so an announcement sent before a focus change is included.
    pub fn changes(&mut self) -> io::Result<u64> {
        self.queue
            .roundtrip(&mut self.state)
            .map_err(io::Error::other)?;
        Ok(self.state.changes)
    }

    /// Read the current selection as text. `Ok(None)` means it is empty or
    /// offers no text.
    pub fn read(&mut self) -> io::Result<Option<String>> {
        self.changes()?;
        let Some(offer) = self
            .state
            .latest
            .as_ref()
            .and_then(|d| self.state.devices.iter().find(|x| x.inner() == d))
            .and_then(|d| d.data().selection_offer())
        else {
            return Ok(None);
        };
        let Some(mime) = offer.with_mime_types(|types| {
            MIME.into_iter()
                .find(|m| types.iter().any(|t| t == m))
                .map(str::to_owned)
        }) else {
            return Ok(None);
        };
        let pipe = offer.receive(mime).map_err(|e| match e {
            sctk::data_device_manager::data_offer::DataOfferError::Io(e) => e,
            e => io::Error::other(e),
        })?;
        self.conn.flush().map_err(io::Error::other)?;
        let mut file = std::fs::File::from(OwnedFd::from(pipe));
        let data = drain(&mut file, IDLE, TOTAL, LIMIT)?;
        Ok(Some(String::from_utf8(data).unwrap_or_else(|e| {
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        })))
    }
}

/// Read a pipe to its end, giving up after `idle` without data, after
/// `total` overall or past `limit` bytes.
pub fn drain(
    file: &mut std::fs::File,
    idle: Duration,
    total: Duration,
    limit: usize,
) -> io::Result<Vec<u8>> {
    let start = Instant::now();
    let mut data = Vec::new();
    let mut chunk = vec![0; 64 << 10];
    loop {
        let left = total.saturating_sub(start.elapsed()).min(idle);
        if left.is_zero() {
            return Err(timed_out());
        }
        let timeout = Timespec::try_from(left).map_err(io::Error::other)?;
        let mut fds = [PollFd::new(file, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(0) => return Err(timed_out()),
            Ok(_) => (),
            Err(e) if e == rustix::io::Errno::INTR => continue,
            Err(e) => return Err(e.into()),
        }
        match file.read(&mut chunk) {
            Ok(0) => return Ok(data),
            Ok(n) if data.len() + n > limit => {
                return Err(io::Error::new(
                    ErrorKind::FileTooLarge,
                    format!("clipboard is larger than {} MiB", limit >> 20),
                ));
            }
            Ok(n) => data.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::WouldBlock) => (),
            Err(e) => return Err(e),
        }
    }
}

fn timed_out() -> io::Error {
    io::Error::new(
        ErrorKind::TimedOut,
        "the clipboard owner did not send its data in time",
    )
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat) {
        self.devices.push(self.manager.get_data_device(qh, &seat))
    }
    fn new_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, _: Capability) {}
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        _: Capability,
    ) {
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        self.devices.retain(|d| d.data().seat() != &seat);
        if self
            .latest
            .as_ref()
            .is_some_and(|l| !self.devices.iter().any(|d| d.inner() == l))
        {
            self.latest = None
        }
    }
}

impl DataDeviceHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, device: &WlDataDevice) {
        self.latest = Some(device.clone());
        self.changes += 1;
    }
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
}

impl DataOfferHandler for State {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

// This queue never creates a data source; 5ed publishes through its writer.
impl DataSourceHandler for State {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: String,
        _: sctk::data_device_manager::WritePipe,
    ) {
    }
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![SeatState];
}

delegate_registry!(State);
delegate_seat!(State);
delegate_data_device!(State);

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pipe() -> (std::fs::File, std::fs::File) {
        let (r, w) = rustix::pipe::pipe().unwrap();
        (r.into(), w.into())
    }

    #[test]
    fn drains_until_the_writer_closes() {
        let (mut r, mut w) = pipe();
        let writer = std::thread::spawn(move || {
            w.write_all(b"clip").unwrap();
            std::thread::sleep(Duration::from_millis(50));
            w.write_all(b"board").unwrap();
        });
        let data = drain(&mut r, IDLE, TOTAL, LIMIT).unwrap();
        writer.join().unwrap();
        assert_eq!(data, b"clipboard");
    }

    #[test]
    fn a_silent_owner_times_out() {
        let (mut r, _w) = pipe();
        let start = Instant::now();
        let err = drain(&mut r, Duration::from_millis(100), TOTAL, LIMIT).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn a_trickling_owner_hits_the_total_limit() {
        let (mut r, mut w) = pipe();
        let writer = std::thread::spawn(move || {
            while w.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let err = drain(
            &mut r,
            Duration::from_millis(200),
            Duration::from_millis(300),
            LIMIT,
        )
        .unwrap_err();
        assert_eq!(err.kind(), ErrorKind::TimedOut);
        drop(r);
        writer.join().unwrap();
    }

    #[test]
    fn oversized_selections_are_rejected() {
        let (mut r, mut w) = pipe();
        let writer = std::thread::spawn(move || {
            let _ = w.write_all(&[b'a'; 4096]);
        });
        let err = drain(&mut r, IDLE, TOTAL, 1000).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::FileTooLarge);
        writer.join().unwrap();
    }
}
