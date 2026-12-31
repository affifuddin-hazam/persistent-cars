# Changelog

## v1.2.0

- **See your parking spots.** Highlight Set parking slots here in the F2 menu and every spot lights up on the ground: your
  kept cars' spots in colour with their number, free ones white. Your parked cars get real lamps under them. The left key
  sets how bright, 1 to 5; it starts at 3.
- **Park on a free spot and the car is saved.** Drive any car onto a free spot, get out, and it is a kept car. A kept car
  parked on another free spot moves its spot there.
- **LOADOUT at a kept car's trunk.** Open the trunk and the game's own weapon wheel button is there, as it is at the
  game's personal cars. It takes the place of Stow Longarms at those cars.
- **Kept cars keep out of other cars.** They could come back inside a street car or another kept one. The mod now looks at how long and wide each car is, waits until the
  street's own cars are there, and takes a free spot when somebody stands on yours. If a car turns up in one of yours
  later, yours moves to a free spot. Other cars are never touched.
- **Bring it here** picks another side of you when a car stands to your right.
- **Only your own car is the kept one.** A stranger's car of a model you keep is never taken for yours, and a kept car no
  longer comes back twice.
- **A new parking lot takes only the kept cars standing there.** Every kept car used to move to the lot you saved last.
- **Police and other special versions come back whole.** Some came back as four wheels without a body.
- With every spot taken, a car goes on level, empty ground near its own spot, never up in the trees.
- Stash bags go along when a kept car gets another spot.
- Forgetting a car no longer mixes up the cars after it in the list.
- **Runs on Tequila**, native mode too. The mod turned itself off there ("this exe is ...").
- **Starts when your launcher loads it before ViceHook.** It then did nothing at all: no banner, no menu, no log.
- **The menu no longer opens empty** when your launcher loads the mod from another folder than ViceHook.dll.
- **Works beside other mods that hook the same game functions.** The mod used to turn itself off then ("the game's code
  is not what it should be"). If it still has to, the log names the function.

## v1.1.0

- **Stash bags stay in the trunk.** A stash bag (with its money) stowed in a kept car is still in its trunk after you
  load in again, ready to open from outside without getting in first.
- **Lights and blinkers fixed.** Some kept cars came back with dead headlights and blinkers; each kept car now has its
  lights set up again from its parts once it is back.
- **Blinkers on U and O.** Left and right blinker of the car you sit in; press both for hazards. Change them in the ini
  (`blink_left`, `blink_right`).
- **Two of the same model.** You can keep two cars of one model, each with its own row; neither is taken for a copy
  of the other.
- A kept car that comes out on its side or roof is set back on its wheels.
- A kept car no longer gets moved again and again when another car stands next to its slot.
- Remove extra copies counts each copy once.
- Guns in the trunk aren't kept yet: that's the next update.

## v1.0.0

First release.

- Keep up to 12 cars and bikes. Every time you load in, each comes back on its own parking slot at your safehouse
  (or, with no free slot, where you last left it), made yours, not stolen, tracker off.
- A kept car's parts are saved while you drive it (a mod shop visit is remembered) and put back when it comes.
- Set parking slots here: the cars and bikes standing around you become the slots.
- F2 menu: the CARS card (the car you are in, Keep, Forget, slots, Remove extra copies) and the MY CARS card (every
  kept car with its photo, where it is, how far and which way; Show on map, Teleport there, Bring it here).
- Only a car standing still on a kept car's own slot is taken as that car: traffic of the same model is left alone.
- A car registered to your garage can't be kept (the game moves registered cars itself).
- Load banner under Persistent Bodyguard's when both mods are installed.
