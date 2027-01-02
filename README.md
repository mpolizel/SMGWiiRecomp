# SMGWiiRecomp

<a href="https://recomplauncher.com"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

<p align="center">
  <a href="https://buymeacoffee.com/mpolizel"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-support%20more%20ports-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black" alt="Buy me a coffee"></a>
</p>

**This project is free and always will be.** Every port in this series, Super Mario Galaxy included,
is built with many hours of AI-assisted reverse engineering, and that AI time is paid. If you
enjoy playing it, a coffee at **[buymeacoffee.com/mpolizel](https://buymeacoffee.com/mpolizel)**
keeps the AI running so **more games can be ported to PC**. Any amount helps, and thank you!

**Super Mario Galaxy** (Wii) recompiled to run natively on PC: Windows, and Linux (untested so far).

Nothing of the game comes with it. It is built on your PC from your own copy of the game
(RMGE01), with the Wii recomp engine in this
repository (see ENGINE.md): the game's program is turned into Rust and compiled, and plays on your graphics card
with Vulkan, at any resolution and aspect ratio, with the fps unlocked.

## Release candidate

This is still a **release candidate (RC)**, not a finished release: you may run into bugs, and your
reports are what gets them fixed. If anything goes wrong, please
[open an issue](https://github.com/mpolizel/SMGWiiRecomp/issues) and tell us:

- what happened and where in the game, with a screenshot (F12) if it can be seen;
- your graphics card, your system and the version you played;
- the log, `game.log`: the **Logs** button in RecompLauncher, or the `logs` folder beside the
  game's folder.

Known issues: Brief picture glitches were seen with HDR and an ultrawide picture on.

## Playing

**With RecompLauncher** (the easy way): add SMGWiiRecomp in [RecompLauncher](https://recomplauncher.com),
pick your copy of the game, and press Play. It builds the game the first time (about 15 minutes;
it installs Rust, and on Windows Microsoft's C++ build tools, if you allow it).

**By hand**: download the release for your system, and from a terminal in its folder:

```
SMGWiiRecomp prepare --game=<your disc image or extracted folder> --out=<folder> --accept-rust-license --accept-microsoft-license
SMGWiiRecomp play --out=<folder>
```

Your copy can be an RVZ or WIA image made with Dolphin, an ISO, WBFS or CISO image (these need the
Wii's common key: `--common-key=<file>`), or a folder Dolphin extracted it to.

On Windows, `prepare` also fetches the upscalers you ask for, from their makers, when you accept
their licences: `--dlss --accept-nvidia-license`, `--fsr --accept-amd-license`,
`--xess --accept-intel-license`. Turn one on in the settings (F2).

## Graphics: the automatic setting

**You do not have to set anything.** The first time you play, the game is on **Automatic**: it finds
out by itself how good a picture your graphics card can draw without losing smoothness.

1. **First start**: it makes a careful guess from your graphics card and the size of your window.
2. **While you play**: it measures how hard your graphics card really works. That takes about two and
   a half minutes of play, with the settings closed and the window not minimised. Play a level rather
   than staying on the title screen, for a better measurement.
3. **Next start**: the game uses the best quality that fits. If it turns out too heavy later on, it
   goes down a step at the start after that.

The quality never changes by itself in the middle of a game. To have the new one at once, press
**F2**, open **Graphics** and press **Use It Now** beside "Found as you played". If that line is not
there, the game is still measuring, or what you have already suits your computer.

The choices are in **F2 > Graphics > Preset**:

| Preset | What it does |
|---|---|
| **Automatic** | The game chooses, as above. Recommended. |
| **Path tracing** | Also chosen for your computer, but with traced light and shadows: much heavier. Only there if your graphics card has ray tracing, and never turned on by itself. It uses an upscaler (DLSS or FSR, for example) where one is installed. |
| **Performance** | The window's own resolution, no anti-aliasing: the lightest of the fixed ones. |
| **Balanced** | The window's own resolution, 2x anti-aliasing. |
| **Quality** | The window's own resolution, 4x anti-aliasing. |
| **Ultra** | Twice the resolution across and down, 8x anti-aliasing: for powerful graphics cards. |
| **Custom** | Your own mix of the settings below it. |

- **Your own settings are safe.** Change the resolution, anti-aliasing, filtering, upscaler or path
  tracing by hand and the preset becomes Custom: the game leaves them alone from then on. If you had
  changed them in an earlier version, they stay as they were.
- **To go back to the automatic setting**, choose **Automatic** in Preset.
- With another graphics card, or a window of a clearly different size, it measures again by itself.
- **Did the game drop to 60 fps?** The graphics card cannot keep up with the quality chosen. Choose
  Automatic, or a lighter preset.

## Controls

Keyboard and mouse, any gamepad (as a Wii Remote and Nunchuk; one with motion sensors tilts and
points), or a real Wii Remote. F2 opens the settings, F3 the fps counter, F12 takes a screenshot.

## Your saves

They are in the `nand` folder, beside `settings.toml`. Before the game writes over a save, the save
as it was is copied into the `saves` folder there, in a folder named as the save: once each time you
play (and each hour of a long session), the newest ten. To go back to one, close the game, copy the
backup over the save of that name in `nand/title/00010000/524d4745/data`, and give it the save's name.

## Licence

GPL-3.0-or-later (see LICENSE). The engine is based on FaceShip (GPL-3) and parts of wiikit (MIT).
This project is not affiliated with Nintendo or the game's makers.

<p align="center">
  Enjoying Super Mario Galaxy Recomp? <a href="https://buymeacoffee.com/mpolizel"><b>☕ Buy me a coffee</b></a> to help
  bring the next game to PC.
</p>
