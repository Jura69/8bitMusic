// SPDX-License-Identifier: GPL-3.0-or-later

//! Dedicated STA driver thread (`CoInitializeEx(COINIT_APARTMENTTHREADED)`), Win32 message pump
//! (`MsgWaitForMultipleObjects` + `PeekMessageW`), and safe teardown sequence for `IASIO`.

use crate::control::asio_probe::{
    cleanup_win32_sta, co_create_asio_instance, create_asio_message_window, init_asio_ptr,
};
use crate::control::driver_registry::{AsioSpecificError, resolve_registered_driver};
use crate::control::rt_context_alloc::{
    AsioInstanceGuard, call_asio_future_io, configure_asio_pcm_buffers,
};
use crate::ffi::ffi_iasio_vtable::{ASE_OK, IAsio, kASIOPCMFormat, kAsioSetIoFormat};
use crate::rt::rt_context::AsioRtContext;
use crate::rt::rt_context_slot::{publish_rt_context, reclaim_rt_context};
use bitmusic_engine_core::{
    DeviceFormat, HashTap, OpenFailure, OpenOptions, OutputError, OutputShared, TapReport,
};
use core::ffi::c_void;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW,
    QS_ALLINPUT, TranslateMessage, WM_NULL,
};

pub type AsioDriverFactory = Arc<dyn Fn() -> Result<*mut IAsio, AsioSpecificError> + Send + Sync>;
type OptCtx = Option<Box<AsioRtContext>>;
type OpenTuple = (*mut IAsio, usize, [*mut u8; 2], [*mut u8; 2], bool);
type OpenTx = SyncSender<Result<usize, OpenFailure>>;

pub(crate) enum StaCmd {
    Start(SyncSender<Result<(), OutputError>>),
    Stop(SyncSender<Result<(), OutputError>>),
    Close(SyncSender<Result<Option<TapReport>, OutputError>>),
}

pub(crate) struct StaOpenRequest {
    pub driver_id: Option<String>,
    pub custom_factory: Option<AsioDriverFactory>,
    pub format: DeviceFormat,
    pub consumer: rtrb::Consumer<u8>,
    pub shared: Arc<OutputShared>,
    pub opts: OpenOptions,
    pub guard: AsioInstanceGuard,
}

pub(crate) struct AsioStaHandle {
    pub cmd_tx: Sender<StaCmd>,
    pub hwnd_raw: usize,
    pub join_handle: JoinHandle<()>,
}

impl AsioStaHandle {
    pub fn signal_wake(&self) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            // SAFETY: `hwnd` is a valid message-only window alive until `Close` completes.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
        }
    }
}

pub(crate) fn spawn_asio_sta_thread(req: StaOpenRequest) -> Result<AsioStaHandle, OpenFailure> {
    let (open_tx, open_rx) = mpsc::sync_channel::<Result<usize, OpenFailure>>(1);
    let (cmd_tx, cmd_rx) = mpsc::channel::<StaCmd>();
    let j = thread::Builder::new()
        .name("bitmusic-asio-sta".into())
        .spawn(move || run_sta_thread(req, open_tx, cmd_rx))
        .expect("failed to spawn bitmusic-asio-sta thread");
    match open_rx.recv().expect("ASIO STA thread died during open") {
        Ok(h) => Ok(AsioStaHandle {
            cmd_tx,
            hwnd_raw: h,
            join_handle: j,
        }),
        Err(fail) => {
            let _ = j.join();
            Err(fail)
        }
    }
}

unsafe fn open_sta_driver(r: &StaOpenRequest, hwnd: HWND) -> Result<OpenTuple, OutputError> {
    // SAFETY: Caller initialized STA COM on this thread; `hwnd` is a valid message-only window.
    unsafe {
        let asio = match &r.custom_factory {
            Some(f) => f()?,
            None => {
                co_create_asio_instance(&resolve_registered_driver(r.driver_id.as_deref())?.guid)?
            }
        };
        let res =
            init_asio_ptr(asio, hwnd).and_then(|()| configure_asio_pcm_buffers(asio, &r.format));
        if res.is_err() {
            let _ = ((*(*asio).lp_vtbl).release)(asio);
        }
        res.map(|(sz, c0, c1, rdy)| (asio, sz, c0, c1, rdy))
    }
}

fn run_sta_thread(req: StaOpenRequest, open_tx: OpenTx, cmd_rx: Receiver<StaCmd>) {
    // SAFETY: Initializes STA COM on this dedicated driver thread and pairs with `cleanup_win32_sta`.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let init_res = create_asio_message_window()
            .and_then(|hwnd| open_sta_driver(&req, hwnd).map(|v| (hwnd, v)));
        let (f, c, s, _g, o) = (req.format, req.consumer, req.shared, req.guard, req.opts);
        let Ok((hwnd, (asio, sz, c0, c1, rdy))) = init_res else {
            let error = init_res.unwrap_err();
            let _ = open_tx.send(Err(OpenFailure { error, consumer: c }));
            cleanup_win32_sta(HWND::default());
            return;
        };
        let nb = o.native_bits.unwrap_or(f.valid_bits);
        let tap = o.hash_tap.then(|| HashTap::with_native_bits(f, nb));
        let ctx = Box::new(AsioRtContext::new(f, sz, c0, c1, c, s, tap, asio, rdy));
        let _ = open_tx.send(Ok(hwnd.0 as usize));
        drop(open_tx);
        sta_pump_loop(asio, hwnd, cmd_rx, Some(ctx));
    }
}

unsafe fn stop_reclaim(a: *mut IAsio, run: &mut bool, s: &mut OptCtx) -> Result<(), OutputError> {
    if *run {
        // SAFETY: `a` is valid on the STA thread.
        let _ = unsafe { ((*(*a).lp_vtbl).stop)(a) };
        *run = false;
    }
    match reclaim_rt_context(Duration::from_secs(1)) {
        Ok(Some(mut c)) => {
            c.check_flush_stopped();
            *s = Some(c);
            Ok(())
        }
        Ok(None) => Ok(()),
        Err(msg) => Err(OutputError::BackendError(msg.to_owned())),
    }
}

unsafe fn sta_pump_loop(a: *mut IAsio, h: HWND, rx: Receiver<StaCmd>, mut st: OptCtx) {
    let (mut run, mut msg) = (false, MSG::default());
    'pump: loop {
        // SAFETY: Pumps pending Win32 messages, handles STA commands, and waits up to 10ms.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Some(ref mut ctx) = st {
                ctx.check_flush_stopped();
            }
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    StaCmd::Start(reply) => {
                        let res = if let Some(mut ctx) = st.take() {
                            ctx.check_flush_stopped();
                            publish_rt_context(ctx);
                            let rc = ((*(*a).lp_vtbl).start)(a);
                            if rc == ASE_OK {
                                run = true;
                                Ok(())
                            } else {
                                let _ = stop_reclaim(a, &mut run, &mut st);
                                Err(AsioSpecificError::DriverError(format!("start: {rc}")).into())
                            }
                        } else {
                            Ok(())
                        };
                        let _ = reply.send(res);
                    }
                    StaCmd::Stop(reply) => {
                        let _ = reply.send(stop_reclaim(a, &mut run, &mut st));
                    }
                    StaCmd::Close(reply) => {
                        let stop_res = stop_reclaim(a, &mut run, &mut st);
                        if stop_res.is_ok() {
                            let _ = ((*(*a).lp_vtbl).dispose_buffers)(a);
                            let _ = call_asio_future_io(a, kAsioSetIoFormat, kASIOPCMFormat);
                            let _ = ((*(*a).lp_vtbl).release)(a);
                        }
                        let mut c = st.take();
                        if let Some(ref mut ctx) = c {
                            ctx.check_flush_stopped();
                        }
                        let _ = reply
                            .send(stop_res.map(|()| c.and_then(|x| x.tap.map(|t| t.report()))));
                        break 'pump;
                    }
                }
            }
            let _ = MsgWaitForMultipleObjects(None, false, 10, QS_ALLINPUT);
        }
    }
    cleanup_win32_sta(h);
}
