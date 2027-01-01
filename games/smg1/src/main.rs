//! Super Mario Galaxy (RMGE01) on the engine.

use sb4_host::pad::{Callback, PadLibrary, Speaker};
use sb4_host::{Code, Cpu, Port};
use sb4_hw::GuestOs;
use sb4_runtime::Mem;
use sb4_settings::{HudPlacement, Settings};

mod widescreen;

sb4_host::os_hooks!(save_context: orig_fn_804a379c, init_context: orig_fn_804a3980);
sb4_host::pad_hooks!(probe: orig_fn_804d8acc, get_info_async: orig_fn_804d8de0, control_motor: orig_fn_804d9000);
sb4_host::speaker_hooks!(
    control: orig_fn_804d996c,
    is_enabled: orig_fn_804d9928,
    can_send: orig_fn_804db144,
    send: orig_fn_804db1c8,
    encode: orig_fn_80454e84,
);

static PADS: PadLibrary = PadLibrary {
    kpad_channel0: 0x8061_d340,
    kpad_channel_size: 7160,
    // This older library's connections are WPAD's own (`WPADSetConnectCallback`, 804d8bc0).
    connect_callback: Callback::Wpad(0x8A4),
    repeat: 0x1B8C,
    status_size: 0x84,
    wpad_blocks: 0x8066_0170,
    extension_callback: 0x8A0,
    motor_enabled: Some(0x806a_3164),
    remote_idle: Some(0x806a_2e6c),
    nunchuk: true,
    speaker: Some(Speaker { volume: 0x806a_3162 }),
    wheel: false,
};

/// The game's system object; its controller holder is at `[[this] + 0x20] + 0x24` (803ab558).
const GAME_SYSTEM: u32 = 0x806a_1228;

/// Where the sound system's per-sound mix returns to, for each kind of sound: the effects (and
/// one as it starts), the sequences and the streams. (Galaxy 2's code, at other addresses. None of
/// this game's effects is music by its name, as some of Galaxy 2's are.)
const MIX_OF_EFFECT: [u32; 2] = [0x8049_6bf4, 0x8049_6d14];
const MIX_OF_MUSIC: [u32; 2] = [0x8049_8b00, 0x8049_a8fc];

unsafe extern "Rust" {
    safe fn orig_fn_80499934(c: &mut Cpu);
    safe fn orig_fn_80350210(c: &mut Cpu);
}

/// `JAISoundParams::mixOutAll`, with the music or the effects volume in it.
#[unsafe(no_mangle)]
pub fn hle_sound_mix(c: &mut Cpu) {
    use sb4_host::sound::Class;
    let class = match c.lr {
        lr if MIX_OF_EFFECT.contains(&lr) => Some(Class::Effects),
        lr if MIX_OF_MUSIC.contains(&lr) => Some(Class::Music),
        _ => None,
    };
    sb4_host::sound::jaudio_mix(c, class, |c| orig_fn_80499934(c));
}

/// The text speed (see `sb4_host::text`).
#[unsafe(no_mangle)]
pub fn hle_text_appear(c: &mut Cpu) {
    sb4_host::text::appear(c, |c| orig_fn_80350210(c));
}

struct Galaxy;

impl Port for Galaxy {
    fn title(&self) -> &str {
        "Super Mario Galaxy"
    }

    fn code(&self) -> Code {
        Code {
            game_id: sb4_code::GAME_ID,
            entry_point: sb4_code::ENTRY_POINT,
            functions: &sb4_code::FUNCTIONS,
            code: &sb4_code::CODE,
            noreturn: &sb4_code::NORETURN,
            idle: &sb4_code::IDLE,
            modules: &sb4_code::MODULE_TEXT,
            pokes: &sb4_code::MODULE_POKES,
            intro: &sb4_code::INTRO,
        }
    }

    fn guest_os(&self) -> GuestOs {
        GuestOs { dispatch_interrupt: 0x804a_8578, decrementer_callback: 0x804a_2370 }
    }

    fn offers(&self) -> sb4_host::Offers {
        sb4_host::Offers { language: true, text_speed: true, sound_classes: true, ..sb4_host::Offers::NONE }
    }

    fn commit(&self) -> Option<&'static str> {
        None
    }

    fn pads(&self) -> Option<&'static PadLibrary> {
        Some(&PADS)
    }

    fn widens(&self) -> bool {
        true
    }

    fn reshapes(&self) -> bool {
        true
    }

    fn configure(&self, mem: &Mem, aspect: f64, hud_at_edges: bool) {
        // The game reads its layout width while it starts, so this comes before it runs.
        widescreen::configure(mem, aspect, hud_at_edges);
    }

    fn reshape(&self, mem: &Mem, aspect: f64) {
        widescreen::reshape(mem, aspect);
    }

    fn settings_changed(&self, before: &Settings, after: &Settings) {
        if after.display.hud != before.display.hud {
            widescreen::set_hud_at_edges(after.display.hud == HudPlacement::Edges);
        }
    }

    fn pads_ready(&self, mem: &Mem) -> bool {
        let pointer = |addr: u32| Mem::is_ram(addr, 4).then(|| mem.r32(addr)).filter(|&p| p != 0);
        pointer(GAME_SYSTEM).and_then(|p| pointer(p + 0x20)).and_then(|p| pointer(p + 0x24)).is_some()
    }
}

/// Would link the HOME menu's module and look up its seven functions.
#[unsafe(no_mangle)]
pub fn hle_home_menu_load(_c: &mut Cpu) {}

/// Each of the seven: 0 from `HBMGetSelectBtnNum` means the menu has closed.
#[unsafe(no_mangle)]
pub fn hle_home_menu_call(c: &mut Cpu) {
    c.r[3] = 0;
}

fn main() -> std::process::ExitCode {
    sb4_host::run(&Galaxy)
}
