#!/usr/bin/env python3
"""Import the small set of HOI4 interface icons used by the command UI.

Images are read from a user's installed game and written only to the local,
git-ignored data/hoi4/ui folder. Nothing is committed or redistributed.

    py -3 tools/import_hoi4_command_icons.py --game "E:/Games/Hearts of Iron IV"
"""
from __future__ import annotations

import argparse
from pathlib import Path

# key -> path relative to the HOI4 installation.
ICONS = {
    "army/attack": "gfx/interface/unitcontrol/order_draw_offence_btn.dds",
    "army/defend": "gfx/interface/unitcontrol/order_draw_defence_btn.dds",
    "army/fallback": "gfx/interface/unitcontrol/order_draw_fallback_btn.dds",
    "army/blitz": "gfx/interface/unitcontrol/order_draw_blitz_btn.dds",
    "army/area_defense": "gfx/interface/unitcontrol/order_area_defense_btn.dds",
    "army/delete_order": "gfx/interface/unitcontrol/order_delete_btn.dds",
    "army/execute": "gfx/interface/unitcontrol/execute_btn_play.dds",
    "army/stop": "gfx/interface/unitcontrol/execute_btn_stop.dds",
    "army/division": "gfx/interface/division_icon.dds",
    "army/tab": "gfx/interface/armyoverview_army_tab.dds",
    "army/selection": "gfx/interface/unitcontrol/order_assign_units_btn.dds",
    "army/strategic": "gfx/interface/unitcontrol/order_reshape_btn.dds",
    "construction/icon": "gfx/interface/construction_icon.dds",
    "construction/map": "gfx/interface/construction_mapicon.dds",
    "construction/progress": "gfx/interface/construction_progressbar.dds",
    "construction/civ_factory": "gfx/interface/construction/civ_factory_output_icon.dds",
    "construction/dockyard": "gfx/interface/dockyard_icon.dds",
    "construction/refinery": "gfx/interface/refinery_icon.dds",
    "construction/silo": "gfx/interface/silo_icon.dds",
    "production/infantry": "gfx/interface/add_prod_inf_art_line.dds",
    "production/armor": "gfx/interface/add_prod_armour_line.dds",
    "production/air": "gfx/interface/add_prod_aircraft_line.dds",
    "production/close": "gfx/interface/close_production_line.dds",
    "production/civ_factory": "gfx/interface/construction/civ_factory_output_icon.dds",
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True, help="Installed HOI4 root")
    parser.add_argument("--out", type=Path, default=Path("data/hoi4/ui"))
    args = parser.parse_args()
    try:
        from PIL import Image
    except ImportError:
        parser.error("Pillow is required: py -3 -m pip install Pillow")

    game = args.game.resolve()
    out = args.out.resolve()
    copied = 0
    skipped = []
    for key, relative in ICONS.items():
        source = game.joinpath(*relative.replace("\\", "/").split("/"))
        if not source.is_relative_to(game) or not source.is_file():
            skipped.append(relative)
            continue
        target = out / (key + ".png")
        target.parent.mkdir(parents=True, exist_ok=True)
        try:
            with Image.open(source) as image:
                image.load()
                frame = image.crop((0, 0, image.width, image.height)).convert("RGBA")
                frame.thumbnail((128, 128), Image.Resampling.LANCZOS)
                frame.save(target, "PNG")
            copied += 1
        except (OSError, ValueError) as error:
            skipped.append(f"{relative}: {error}")
    # Building icons are packed into one 27-frame strip. The frame numbers
    # come from common/buildings/00_buildings.txt (icon_frame = N).
    strip = game / "gfx/interface/buildings/building_icon_strip.dds"
    building_frames = {
        "civilian": 1,
        "military": 2,
        "infrastructure": 3,
        "dockyard": 4,
        "refinery": 10,
        "silo": 14,
        "rocket": 12,
        "reactor": 13,
    }
    if strip.is_file():
        try:
            with Image.open(strip) as sheet:
                sheet.load()
                frame_w = sheet.width / 27.0
                for name, frame in building_frames.items():
                    left = int(frame * frame_w)
                    right = min(int((frame + 1) * frame_w), sheet.width)
                    target = out / "construction" / (name + ".png")
                    target.parent.mkdir(parents=True, exist_ok=True)
                    if right <= left:
                        continue
                    tile = sheet.crop((left, 0, right, sheet.height)).convert("RGBA")
                    tile.thumbnail((96, 96), Image.Resampling.LANCZOS)
                    tile.save(target, "PNG")
                    copied += 1
        except (OSError, ValueError) as error:
            skipped.append(f"building_icon_strip.dds: {error}")

    print(f"Imported {copied} command/building icons to {out}")
    if skipped:
        print("Unavailable:")
        for item in skipped:
            print(" ", item)
    print("These images come from your installed game; do not commit or redistribute them.")


if __name__ == "__main__":
    main()
