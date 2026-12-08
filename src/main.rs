//! Tiny dancing desktop sprites. One binary; the character is picked from
//! the command name (symlink it as `uishig` to get Ui).
//!   kaiyuki | uishig          start her (no-op if already running)
//!   kaiyuki stop | uishig stop
//! Left-drag to move, right-click to quit.

use std::io::Cursor;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::x11::{EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType};
use winit::window::{Window, WindowId, WindowLevel};

static KAIYUKI: &[u8] = include_bytes!("dancer.gif");
static UISHIG: &[u8] = include_bytes!("uishig.gif");

const NAMES: &[&str] = &["kaiyuki", "uishig"];

fn sprite(name: &str) -> &'static [u8] {
    match name {
        "uishig" => UISHIG,
        _ => KAIYUKI,
    }
}

// ---------- GIF player (streams frames; keeps only one canvas in memory) ----------

struct Player {
    data: &'static [u8],
    dec: gif::Decoder<Cursor<&'static [u8]>>,
    w: usize,
    h: usize,
    canvas: Vec<u32>, // 0xAARRGGBB, premultiplied (alpha is 0 or 255 here)
    prev: Option<(usize, usize, usize, usize, gif::DisposalMethod)>,
}

fn open_decoder(data: &'static [u8]) -> gif::Decoder<Cursor<&'static [u8]>> {
    let mut o = gif::DecodeOptions::new();
    o.set_color_output(gif::ColorOutput::RGBA);
    o.read_info(Cursor::new(data)).expect("bad embedded gif")
}

fn next_frame(dec: &mut gif::Decoder<Cursor<&'static [u8]>>) -> Option<gif::Frame<'static>> {
    let f = dec.read_next_frame().ok()??;
    Some(gif::Frame { buffer: f.buffer.clone().into_owned().into(), ..f.clone() })
}

impl Player {
    fn new(data: &'static [u8]) -> Self {
        let dec = open_decoder(data);
        let (w, h) = (dec.width() as usize, dec.height() as usize);
        Player { data, dec, w, h, canvas: vec![0; w * h], prev: None }
    }

    /// Composite the next frame onto the canvas; returns its delay.
    fn advance(&mut self) -> Duration {
        // dispose of the previous frame
        if let Some((l, t, fw, fh, gif::DisposalMethod::Background)) = self.prev {
            for y in t..(t + fh).min(self.h) {
                for x in l..(l + fw).min(self.w) {
                    self.canvas[y * self.w + x] = 0;
                }
            }
        }
        let f = match next_frame(&mut self.dec) {
            Some(f) => f,
            None => {
                // end of animation: loop from the top
                self.dec = open_decoder(self.data);
                self.canvas.fill(0);
                self.prev = None;
                match next_frame(&mut self.dec) {
                    Some(f) => f,
                    None => return Duration::from_millis(100),
                }
            }
        };
        let (l, t, fw, fh) = (f.left as usize, f.top as usize, f.width as usize, f.height as usize);
        for y in 0..fh {
            let cy = t + y;
            if cy >= self.h {
                break;
            }
            for x in 0..fw {
                let cx = l + x;
                if cx >= self.w {
                    break;
                }
                let p = &f.buffer[(y * fw + x) * 4..][..4];
                if p[3] != 0 {
                    // GIF transparency is binary, so no premultiply math needed
                    self.canvas[cy * self.w + cx] =
                        0xFF00_0000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
                }
            }
        }
        self.prev = Some((l, t, fw, fh, f.dispose));
        Duration::from_millis((f.delay.max(2) as u64) * 10)
    }
}

// ---------- window ----------

struct App {
    name: &'static str,
    player: Player,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    next: Instant,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (w, h) = (self.player.w as u32, self.player.h as u32);
        let mut attrs = Window::default_attributes()
            .with_title(self.name)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnBottom)
            .with_inner_size(PhysicalSize::new(w, h))
            .with_x11_window_type(vec![WindowType::Utility]); // keeps her out of the taskbar
        if let Some(m) = el.primary_monitor() {
            let s = m.size();
            let p = m.position();
            // each character gets her own spot so they don't overlap
            let slot = NAMES.iter().position(|n| *n == self.name).unwrap_or(0) as i32;
            attrs = attrs.with_position(PhysicalPosition::new(
                p.x + s.width as i32 - w as i32 - 20 - slot * 260,
                p.y + s.height as i32 - h as i32 - 50, // clear a bottom panel
            ));
        }
        let win = Rc::new(el.create_window(attrs).expect("create window"));
        let ctx = softbuffer::Context::new(win.clone()).expect("softbuffer ctx");
        let mut surf = softbuffer::Surface::new(&ctx, win.clone()).expect("softbuffer surface");
        surf.resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap()).unwrap();
        self.surface = Some(surf);
        self.window = Some(win);
        self.next = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => match button {
                MouseButton::Right => el.exit(),
                MouseButton::Left => {
                    if let Some(w) = &self.window {
                        let _ = w.drag_window();
                    }
                }
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                if let Some(surf) = &mut self.surface {
                    if let Ok(mut buf) = surf.buffer_mut() {
                        buf.copy_from_slice(&self.player.canvas);
                        let _ = buf.present();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next {
            let d = self.player.advance();
            self.next = now + d;
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next));
    }
}

fn run(name: &'static str) {
    let pidfile = pidfile(name);
    let _ = std::fs::write(&pidfile, std::process::id().to_string());
    let el = EventLoop::builder().with_x11().build().expect("event loop");
    let mut app = App {
        name,
        player: Player::new(sprite(name)),
        window: None,
        surface: None,
        next: Instant::now(),
    };
    let _ = el.run_app(&mut app);
    let _ = std::fs::remove_file(&pidfile);
}

// ---------- start / stop ----------

fn pidfile(name: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(format!("{name}.pid"))
}

fn running_pid(name: &str) -> Option<i32> {
    let pid: i32 = std::fs::read_to_string(pidfile(name)).ok()?.trim().parse().ok()?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let want = format!("--run\0{name}\0");
    cmdline.windows(want.len()).any(|w| w == want.as_bytes()).then_some(pid)
}

/// Which character: from argv[0] (kaiyuki / uishig symlink), default kaiyuki.
fn name_from_argv0() -> &'static str {
    let a0 = std::env::args().next().unwrap_or_default();
    let base = std::path::Path::new(&a0).file_name().and_then(|s| s.to_str()).unwrap_or("");
    NAMES.iter().copied().find(|n| *n == base).unwrap_or("kaiyuki")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--run") {
        let n = args.get(2).map(String::as_str).unwrap_or("kaiyuki");
        run(NAMES.iter().copied().find(|x| *x == n).unwrap_or("kaiyuki"));
        return;
    }
    let name = name_from_argv0();
    match args.get(1).map(String::as_str) {
        Some("stop") => match running_pid(name) {
            Some(pid) => {
                unsafe { libc::kill(pid, libc::SIGTERM) };
                let _ = std::fs::remove_file(pidfile(name));
                println!("{name} stopped");
            }
            None => println!("{name} isn't running"),
        },
        None | Some("start") => {
            if running_pid(name).is_some() {
                println!("{name} is already dancing");
                return;
            }
            use std::os::unix::process::CommandExt;
            use std::process::{Command, Stdio};
            let exe = std::env::current_exe().expect("current exe");
            let mut cmd = Command::new(exe);
            cmd.args(["--run", name]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            // own session so closing the terminal doesn't take her with it
            unsafe {
                cmd.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
            cmd.spawn().unwrap_or_else(|e| panic!("failed to start {name}: {e}"));
            println!("{name} is dancing");
        }
        Some(_) => {
            eprintln!("usage: {name} [stop]");
            std::process::exit(1);
        }
    }
}
