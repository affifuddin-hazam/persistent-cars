<p align="center"><img src="art/cars-logo.png" width="420" alt="Persistent Cars"></p>

<p align="center"><b>The cars you keep in GTA VI come back every time you load in: parked at your safehouse, with their mods.</b></p>

---

## What it does

- **Keep any car.** Sit in it, press F2, choose Keep this car. Up to 12 cars and bikes.
- **They come back.** Every time you load the game, each kept car is parked on its own slot at your safehouse, made
  yours, not stolen, its tracker off. With no free slot, it comes back where you last left it.
- **With their mods.** A kept car's parts (body kit, wheels, and the rest the game keeps as parts) are saved while you
  drive it, so a mod shop visit is remembered, and put back when it comes.
- **Parking slots.** Park your cars at the safehouse the way you like and choose Set parking slots here once: those
  spots become the slots, cars and bikes kept apart. While that row is highlighted, every spot lights up on the ground,
  with lamps under your parked cars (the left key sets how bright, 1 to 5).
- **Park and it's saved.** Drive a car onto a free spot and get out: it is a kept car now.
- **Spot taken?** If another car stands on a kept car's spot, it takes a free one.
- **Where are my cars.** The MY CARS card lists every kept car with its photo: parked at the safehouse, out on the
  streets, or away, how far and which way. For the picked car: **Show on map**, **Teleport there** (with your car if
  you are in one) or **Bring it here**.
- **Stash bags stay in the trunk.** A stash bag stowed in a kept car, money and all, is still in its trunk when you
  load in again. Open the trunk from outside; no need to get in first.
- **LOADOUT at the trunk.** Open a kept car's trunk and the game's own weapon wheel button
  is there, as at its personal cars.
- **Blinkers.** U and O work the left and right blinker of the car you sit in (both for hazards).
- **Copies cleaned up.** Remove extra copies deletes doubles of your kept cars the game or a reload left behind.
- **Registered cars are the game's.** A car registered to your garage can't be kept too, so the game and the mod never
  move the same car.

## Screenshots

<p align="center">
  <img src="art/shot-menu.jpg" width="720" alt="The CARS and MY CARS cards, in a kept Pegassi Vitello"><br>
  <img src="art/shot-menu-parked.jpg" width="520" alt="Every kept car parked on its slot">
  <img src="art/shot-safehouse.jpg" width="360" alt="Kept cars back on their slots at the safehouse">
</p>

## Requirements

- GTA VI (Xbox Series build 1.0.2.1) running on PC through **Tequila** (native mode too), **VODKA**, **larp** or another
  VIctory-based layer.
- **[ViceHook](https://github.com/0x000NULL/vicehook/releases/latest) 0.10 or newer**, installed in the layer's `mods`
  folder.

## Install

1. Download `PersistentCars-v1.2.0.zip` from [Releases](../../releases).
2. Copy what's in its `mods` folder (`PersistentCars.asi` and the `PersistentCars` folder) into your layer's `mods`
   folder, next to `ViceHook.dll`.
3. Start the game. A small banner shows top left when the mod has loaded.

## How to use it

1. Park your cars at your safehouse, stand among them, press **F2** and choose **Set parking slots here**.
2. Sit in each car you want to keep and choose **Keep this car**.
3. That's it: next time you load in, they are all there.

## Controls

- **F2**: open / close the menu
- **Up / Down**: move in a card
- **Left**, on Set parking slots here: how bright the parking lamps are
- **Left / Right**: switch between the CARS card and MY CARS, and between the picked car's buttons
- **Enter**: choose
- **Backspace**: close
- **U / O**: left / right blinker of the car you sit in

CARS card: Keep this car · Forget this car · Set parking slots here · Remove extra copies.
MY CARS card: Show on map · Teleport there · Bring it here, for the picked car.

## Changing keys

Edit `PersistentCars\PersistentCars.ini` (written the first time the mod runs). Use a letter, a digit, F1 to F12, or
ENTER BKSP SPACE TAB ESC UP DOWN LEFT RIGHT INS DEL HOME END PGUP PGDN NUM0 to NUM9. The key caps on screen follow
what you set. If two actions share a key, both go back to their defaults.

F2 is the default because larp uses F7, F9 and F10, ViceMenu F4, Kerosene F4, F5, F8, F11 and F12, Menyoo F6 and F7,
and Persistent Bodyguard F3.

## Files

- `PersistentCars\kept-cars.tsv`: your kept cars (model, where it was kept, its parts, where you last left it)
- `PersistentCars\kept-slots.txt`: your parking slots (position, facing, car or bike)
- `PersistentCars\kept-trunks.tsv`: what's stowed in your kept cars' trunks
- `PersistentCars\parking-light.txt`: how bright the lamps under your parked cars are, by day and in the dark
- `PersistentCars.log`: what the mod did, for bug reports

## Known issues

- Built for game build 1.0.2.1 only. On any other build the mod turns itself off.
- The menu says "Safehouse", not the safehouse's name: the game gives no names a mod can read. Names are planned.
- Show on map puts the game's marker on the car; the game has no way for a mod to set a waypoint.
- Paint isn't saved yet: only what the game keeps as car parts.
- Guns left in a kept car's trunk aren't kept yet (only stash bags). Take them out before you quit.
- Two items stowed within the same couple of seconds may be saved together; stow one at a time.
- Teleport there and Bring it here are lightly tested.

## Credits

- Runs on **[ViceHook](https://github.com/0x000NULL/vicehook)** (MIT License).
- The game's script functions and the vehicle request are from **gta6master** (MIT License; see `NOTICE.txt`).
- Teleporting is done the way **Kerosene** does it (MIT License; see `NOTICE.txt`).
- Car photos: studio renders of **[Save Garage](https://savegarage.dev)**'s 3D models. The cars are GTA VI's,
  (c) Rockstar Games / Take-Two Interactive, used in a fan-made mod.
- Lettering: **Barlow Condensed** (SIL Open Font License).
- Menu sounds from Freesound, both CC0: "Click 01_Minimal UI Sounds" by cabled_mess and "sfx_rpg_ui_confirm" by
  MATUSTRM.

Persistent Cars is not made, approved or endorsed by Rockstar Games or Take-Two Interactive.

## Build from source

Needs Rust (the version in `rust-toolchain.toml` is installed by rustup on first build) and Visual Studio's C++ build
tools.

1. Open an "x64 Native Tools Command Prompt for VS 2022" in this folder (or set `VCVARS` to your `vcvars64.bat`).
2. Run `build.cmd`. It writes `target\release\PersistentCars.asi`.
3. Copy it, and the `data\PersistentCars` folder, into your layer's `mods` folder next to `ViceHook.dll`.

The menu pictures in `data\PersistentCars\ui` are made by `tools\cars_ui_art.py` (Python with Pillow):
`python tools\cars_ui_art.py data\PersistentCars\ui src\catalog.rs art`; the light on the ground by `tools\light_art.py`.

`cargo test --release` runs the unit tests (no game needed).

## License

Copyright (c) 2026 Apiz Pudin. Persistent Cars is free software under the
[GNU General Public License v3.0](LICENSE): you can use, change and share it, and anything you share that is built
from it must stay under the GPL with its source and this credit. Parts adapted from Kerosene and gta6master keep their
MIT licenses (see `NOTICE.txt`).
