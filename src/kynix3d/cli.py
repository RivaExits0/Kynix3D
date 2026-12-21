"""Command-line interface for Kynix3D: a command-driven 3D editor.

Usage:
    kynix create NAME [--backend auto|build123d|mesh]
    kynix add <primitive> --name N --size W H D [--at X Y Z]
    kynix subtract <target> <tool>
    kynix union <target> <tool>
    kynix intersect <target> <tool>
    kynix move <part> --by X Y Z
    kynix rotate <part> --axis x|y|z --deg D [--pivot X Y Z]
    kynix scale <part> <factor> [--pivot X Y Z]
    kynix rename <old> <new>
    kynix duplicate <old> <new>
    kynix delete <name>
    kynix color <part> <color>
    kynix list [--json]
    kynix info <part> [--json]
    kynix screenshot -o view.png [--view ...] [--only/--hide/--highlight]
    kynix views -o sheet.png
    kynix check [--json] [--strict]
    kynix lint [--json]
    kynix export -o out.stl|step|glb|obj|3mf [--fused | --per-part]
    kynix undo | redo | history
    kynix batch commands.txt

Every command reads scene.json, applies the change, and saves it back.
Units are millimetres. Parts are referred to by name.
Exit codes: 0 success, 1 validation failure, 2 usage error.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from .commands import (
    cmd_add, cmd_animate, cmd_batch, cmd_check, cmd_color, cmd_keyframe,
    cmd_repair,
    cmd_delete, cmd_duplicate, cmd_export, cmd_history,
    cmd_info, cmd_init as cmd_create,
    cmd_intersect, cmd_list, cmd_move, cmd_redo, cmd_rename,
    cmd_rotate, cmd_scale, cmd_screenshot, cmd_subtract, cmd_undo, cmd_union,
    cmd_views,
    cmd_projects, cmd_use, cmd_rename_project, cmd_duplicate_project,
    cmd_delete_project, cmd_serve,
)
from .errors import KynixError
from .model_cli import (
    cmd_model_build, cmd_model_doctor, cmd_model_export, cmd_model_info,
    cmd_model_new, cmd_model_render, cmd_model_validate, cmd_model_views,
)
from .workspace import (
    create_project, delete_project, duplicate_project, get_active_project,
    list_projects, rename_project, set_active_project, workspace_dir,
)


SCENE_FILE = "scene.json"


def _resolve_scene(args) -> Path:
    """Resolve the scene file from --project, cwd, or workspace."""
    if args.project:
        return Path(args.project) / SCENE_FILE
    if args.scene:
        return Path(args.scene)
    cwd_scene = Path.cwd() / SCENE_FILE
    if cwd_scene.is_file():
        return cwd_scene
    raise KynixError(
        f"no {SCENE_FILE} found in current directory. "
        f"Run 'kynix create <name>' first, or pass --project <dir>."
    )


# -- subcommand builders ---------------------------------------------------

def _add_common(parser):
    parser.add_argument("--scene", default=None,
                        help="path to scene.json (default: ./scene.json)")
    parser.add_argument("--project", default=None,
                        help="project directory containing scene.json")


def _add_primitive_args(sub, name, prim_args_fn):
    p = sub.add_parser(name, help=f"add a {name} primitive")
    p.add_argument("--name", required=True, help="part name")
    p.add_argument("--at", nargs=3, type=float, metavar=("X", "Y", "Z"),
                   default=None, help="position (mm)")
    p.add_argument("--color", default=None, help="part color (hex or name)")
    p.set_defaults(primitive=name)
    prim_args_fn(p)
    p.set_defaults(func=cmd_add)


def _cube_args(p):
    p.add_argument("--size", nargs=3, type=float, metavar=("W", "H", "D"),
                   required=True, help="size in mm")


def _cylinder_args(p):
    p.add_argument("--radius", type=float, required=True, help="radius (mm)")
    p.add_argument("--height", type=float, required=True, help="height (mm)")
    p.add_argument("--axis", choices=("x", "y", "z"), default="z",
                   help="cylinder axis (default z)")


def _sphere_args(p):
    p.add_argument("--radius", type=float, required=True, help="radius (mm)")


def _cone_args(p):
    p.add_argument("--radius-bottom", type=float, required=True,
                   dest="radius_bottom", help="bottom radius (mm)")
    p.add_argument("--radius-top", type=float, required=True,
                   dest="radius_top", help="top radius (mm)")
    p.add_argument("--height", type=float, required=True, help="height (mm)")
    p.add_argument("--axis", choices=("x", "y", "z"), default="z",
                   help="cone axis (default z)")


def _torus_args(p):
    p.add_argument("--major-radius", type=float, required=True,
                   dest="major_radius", help="major radius (mm)")
    p.add_argument("--minor-radius", type=float, required=True,
                   dest="minor_radius", help="minor radius (mm)")


def _polygon_args(p):
    p.add_argument("--points", nargs="+", type=float, required=True,
                   help="x y pairs for the 2D polygon")
    p.add_argument("--height", type=float, required=True, help="extrude height (mm)")


def _wedge_args(p):
    p.add_argument("--length", type=float, required=True, help="length (mm)")
    p.add_argument("--width", type=float, required=True, help="width (mm)")
    p.add_argument("--height", type=float, required=True, help="height (mm)")


def _pipe_args(p):
    p.add_argument("--outer-radius", type=float, required=True,
                   dest="outer_radius", help="outer radius (mm)")
    p.add_argument("--inner-radius", type=float, required=True,
                   dest="inner_radius", help="inner radius (mm)")
    p.add_argument("--height", type=float, required=True, help="height (mm)")
    p.add_argument("--axis", choices=("x", "y", "z"), default="z",
                   help="pipe axis (default z)")


# -- main parser -----------------------------------------------------------

def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="kynix",
        description="Kynix3D: command-driven headless 3D editor.",
    )
    parser.add_argument("--version", action="version",
                        version="%(prog)s 0.2.0")
    parser.add_argument("--verbose", action="store_true",
                        help="show full tracebacks on error")
    sub = parser.add_subparsers(dest="command", metavar="COMMAND")

    # create
    p_create = sub.add_parser("create", help="create a new project")
    p_create.add_argument("name", help="project name")
    p_create.add_argument("--dir", default=".", help="parent directory for the project")
    p_create.add_argument("--backend", choices=("auto", "build123d", "mesh"),
                          default="auto", help="geometry backend")
    p_create.set_defaults(func=cmd_create)

    # add
    p_add = sub.add_parser("add", help="add a primitive part")
    p_add.add_argument("primitive", choices=("cube", "box", "cylinder",
                        "sphere", "cone", "torus", "polygon", "wedge", "pipe",
                        "revolve"),
                       help="primitive type")
    _add_common(p_add)
    p_add.add_argument("--name", required=True, help="part name")
    p_add.add_argument("--at", nargs=3, type=float, metavar=("X", "Y", "Z"),
                       default=None, help="position (mm)")
    p_add.add_argument("--color", default=None, help="part color")
    p_add.add_argument("--size", nargs=3, type=float, metavar=("W", "H", "D"),
                       help="size in mm (cube/box/wedge)")
    p_add.add_argument("--radius", type=float, help="radius (mm)")
    p_add.add_argument("--height", type=float, help="height (mm)")
    p_add.add_argument("--axis", choices=("x", "y", "z"), default="z",
                       help="axis (cylinder/cone/pipe)")
    p_add.add_argument("--radius-bottom", type=float,
                       dest="radius_bottom", help="bottom radius (mm)")
    p_add.add_argument("--radius-top", type=float,
                       dest="radius_top", help="top radius (mm)")
    p_add.add_argument("--points", nargs="+", type=float,
                       help="x y pairs for the 2D polygon")
    p_add.add_argument("--length", type=float, help="length (mm)")
    p_add.add_argument("--width", type=float, help="width (mm)")
    p_add.add_argument("--outer-radius", type=float,
                       dest="outer_radius", help="outer radius (mm)")
    p_add.add_argument("--inner-radius", type=float,
                       dest="inner_radius", help="inner radius (mm)")
    p_add.add_argument("--angle", type=float, default=360,
                       help="revolve angle in degrees (default 360)")
    p_add.add_argument("--segments", type=int, default=64,
                       help="revolve segments (default 64)")
    p_add.set_defaults(func=cmd_add)

    # subtract / union / intersect
    for op_name, op_func, help_text in (
        ("subtract", cmd_subtract, "boolean cut: target minus tool"),
        ("union", cmd_union, "boolean union: target plus tool"),
        ("intersect", cmd_intersect, "boolean intersect: target & tool"),
    ):
        p = sub.add_parser(op_name, help=help_text)
        _add_common(p)
        p.add_argument("target", help="target part name")
        p.add_argument("tool", help="tool part name (consumed)")
        p.set_defaults(func=op_func)

    # move
    p_move = sub.add_parser("move", help="translate a part")
    _add_common(p_move)
    p_move.add_argument("name", help="part name")
    p_move.add_argument("--by", nargs=3, type=float, metavar=("X", "Y", "Z"),
                        required=True, help="offset (mm)")
    p_move.set_defaults(func=cmd_move)

    # rotate
    p_rot = sub.add_parser("rotate", help="rotate a part around its center")
    _add_common(p_rot)
    p_rot.add_argument("name", help="part name")
    p_rot.add_argument("--axis", choices=("x", "y", "z"), default="z",
                       help="rotation axis")
    p_rot.add_argument("--deg", type=float, required=True, help="degrees")
    p_rot.add_argument("--pivot", nargs=3, type=float, metavar=("X", "Y", "Z"),
                       default=None, help="custom pivot point")
    p_rot.set_defaults(func=cmd_rotate)

    # scale
    p_scale = sub.add_parser("scale", help="uniformly scale a part")
    _add_common(p_scale)
    p_scale.add_argument("name", help="part name")
    p_scale.add_argument("factor", type=float, help="scale factor")
    p_scale.add_argument("--pivot", nargs=3, type=float, metavar=("X", "Y", "Z"),
                         default=None, help="custom pivot point")
    p_scale.set_defaults(func=cmd_scale)

    # rename
    p_ren = sub.add_parser("rename", help="rename a part")
    _add_common(p_ren)
    p_ren.add_argument("old", help="current part name")
    p_ren.add_argument("new", help="new part name")
    p_ren.set_defaults(func=cmd_rename)

    # duplicate
    p_dup = sub.add_parser("duplicate", help="duplicate a part")
    _add_common(p_dup)
    p_dup.add_argument("old", help="source part name")
    p_dup.add_argument("new", help="new part name")
    p_dup.set_defaults(func=cmd_duplicate)

    # delete
    p_del = sub.add_parser("delete", help="delete a part")
    _add_common(p_del)
    p_del.add_argument("name", help="part name")
    p_del.set_defaults(func=cmd_delete)

    # color
    p_col = sub.add_parser("color", help="set a part's color")
    _add_common(p_col)
    p_col.add_argument("name", help="part name")
    p_col.add_argument("color", help="color (hex or name)")
    p_col.set_defaults(func=cmd_color)

    # list
    p_list = sub.add_parser("list", help="list all parts")
    _add_common(p_list)
    p_list.add_argument("--json", action="store_true",
                        help="JSON output")
    p_list.set_defaults(func=cmd_list)

    # info
    p_info = sub.add_parser("info", help="part details")
    _add_common(p_info)
    p_info.add_argument("name", help="part name")
    p_info.add_argument("--json", action="store_true", help="JSON output")
    p_info.set_defaults(func=cmd_info)

    # screenshot
    p_ss = sub.add_parser("screenshot", help="render one PNG view")
    _add_common(p_ss)
    p_ss.add_argument("-o", "--output", required=True, help="output PNG path")
    p_ss.add_argument("--view", choices=sorted(
        {"front", "back", "right", "left", "top", "bottom",
         "iso", "iso_back"}), default="iso", help="named view")
    p_ss.add_argument("--az", type=float, default=None, dest="az",
                      help="camera azimuth (degrees)")
    p_ss.add_argument("--el", type=float, default=None, dest="el",
                      help="camera elevation (degrees)")
    p_ss.add_argument("--zoom", type=float, default=None,
                      help="zoom factor (>1 closer)")
    p_ss.add_argument("--distance", type=float, default=None,
                      help="view span in mm")
    p_ss.add_argument("--focus", default=None, help="part to center on")
    p_ss.add_argument("--size", default="900x675",
                      help="WIDTHxHEIGHT px")
    p_ss.add_argument("--only", action="append", default=None,
                      help="render only this part (repeatable, comma-ok)")
    p_ss.add_argument("--hide", action="append", default=None,
                      help="hide this part (repeatable, comma-ok)")
    p_ss.add_argument("--highlight", action="append", default=None,
                      help="highlight PART[:COLOR] (repeatable)")
    p_ss.add_argument("--wireframe", action="store_true",
                      help="wireframe overlay")
    p_ss.add_argument("--section", default=None,
                      help="section cut, e.g. z=10 or x>=0")
    p_ss.add_argument("--bbox", action="store_true",
                      help="draw bounding box")
    p_ss.add_argument("--title", default=None, help="title text")
    p_ss.add_argument("--frame", type=int, default=None,
                      help="render the animated pose at this frame (keyframe ops)")
    p_ss.add_argument("--tolerance", type=float, default=0.1,
                      help="mesh tessellation (mm)")
    p_ss.set_defaults(func=cmd_screenshot)

    # keyframe
    p_kf = sub.add_parser("keyframe", help="record an animation pose delta for a part")
    _add_common(p_kf)
    p_kf.add_argument("name", help="part name")
    p_kf.add_argument("--frame", type=int, required=True, help="frame number (>= 0)")
    p_kf.add_argument("--loc", nargs=3, type=float, metavar=("X", "Y", "Z"),
                      default=None, help="translation delta (mm)")
    p_kf.add_argument("--rotate-axis", choices=("x", "y", "z"), default=None,
                      help="rotation axis")
    p_kf.add_argument("--rotate-deg", type=float, default=0.0, help="rotation (degrees)")
    p_kf.add_argument("--scale", type=float, default=None, help="uniform scale factor")
    p_kf.set_defaults(func=cmd_keyframe)

    # animate (GIF)
    p_anim = sub.add_parser("animate", help="render an animated GIF from keyframes")
    _add_common(p_anim)
    p_anim.add_argument("-o", "--output", required=True, help="output .gif path")
    p_anim.add_argument("--frames", default="0:12",
                        help="frame range, e.g. '0:24' (default 0:12)")
    p_anim.add_argument("--view", choices=sorted(
        {"front", "back", "right", "left", "top", "bottom",
         "iso", "iso_back"}), default="iso", help="named view")
    p_anim.add_argument("--size", default="480x360", help="WIDTHxHEIGHT px per frame")
    p_anim.add_argument("--tolerance", type=float, default=0.1)
    p_anim.set_defaults(func=cmd_animate)

    # views
    p_views = sub.add_parser("views", help="3x3 contact sheet")
    _add_common(p_views)
    p_views.add_argument("-o", "--output", required=True, help="output PNG")
    p_views.add_argument("--size", default="1500x1100")
    p_views.add_argument("--only", action="append", default=None)
    p_views.add_argument("--hide", action="append", default=None)
    p_views.add_argument("--highlight", action="append", default=None)
    p_views.add_argument("--tolerance", type=float, default=0.1)
    p_views.set_defaults(func=cmd_views)

    # check
    p_check = sub.add_parser("check", help="validate the scene")
    _add_common(p_check)
    p_check.add_argument("--json", action="store_true")
    p_check.add_argument("--strict", action="store_true",
                         help="treat warnings as failures")
    p_check.add_argument("--repair", action="store_true",
                         help="automatically separate overlapping parts")
    p_check.add_argument("--gap", type=float, default=0.25,
                         help="minimum clearance in mm (default: 0.25)")
    p_check.add_argument("--max-moves", type=int, default=200,
                         dest="max_moves", help="repair move limit")
    p_check.set_defaults(func=cmd_check)

    # lint: strict validation with a short, agent-friendly name
    p_lint = sub.add_parser("lint", help="validate geometry and fail on warnings")
    _add_common(p_lint)
    p_lint.add_argument("--json", action="store_true")
    p_lint.add_argument("--repair", action="store_true",
                        help="automatically separate overlapping parts")
    p_lint.add_argument("--gap", type=float, default=0.25)
    p_lint.add_argument("--max-moves", type=int, default=200, dest="max_moves")
    p_lint.set_defaults(func=cmd_check, strict=True)

    # repair
    p_repair = sub.add_parser("repair", help="automatically separate overlapping parts")
    _add_common(p_repair)
    p_repair.add_argument("--json", action="store_true")
    p_repair.add_argument("--gap", type=float, default=0.25)
    p_repair.add_argument("--max-moves", type=int, default=200, dest="max_moves")
    p_repair.set_defaults(func=cmd_repair)

    # export
    p_exp = sub.add_parser("export", help="export to STL/STEP/GLB/OBJ")
    _add_common(p_exp)
    p_exp.add_argument("-o", "--output", required=True,
                       help="output file (or dir with --per-part)")
    p_exp.add_argument("--format", choices=("stl", "step", "glb", "obj", "3mf"),
                       default=None, help="format (inferred from extension)")
    mode = p_exp.add_mutually_exclusive_group()
    mode.add_argument("--fused", action="store_true",
                      help="union all parts first")
    mode.add_argument("--per-part", action="store_true",
                      help="one file per part")
    p_exp.add_argument("--tolerance", type=float, default=0.1)
    p_exp.set_defaults(func=cmd_export)

    # undo / redo / history
    p_undo = sub.add_parser("undo", help="undo last command")
    _add_common(p_undo)
    p_undo.set_defaults(func=cmd_undo)

    p_redo = sub.add_parser("redo", help="redo last undone command")
    _add_common(p_redo)
    p_redo.set_defaults(func=cmd_redo)

    p_hist = sub.add_parser("history", help="show command history")
    _add_common(p_hist)
    p_hist.set_defaults(func=cmd_history)

    # batch
    p_batch = sub.add_parser("batch", help="run commands from a file")
    p_batch.add_argument("file", help="path to command file")
    p_batch.set_defaults(func=cmd_batch)

    # workspace / projects
    p_proj = sub.add_parser("projects", help="list projects in workspace")
    p_proj.add_argument("--workspace", default=None, help="workspace directory")
    p_proj.add_argument("--json", action="store_true", help="JSON output")
    p_proj.set_defaults(func=cmd_projects)

    p_use = sub.add_parser("use", help="set active project")
    p_use.add_argument("name", help="project name")
    p_use.add_argument("--workspace", default=None, help="workspace directory")
    p_use.set_defaults(func=cmd_use)

    p_rename_proj = sub.add_parser("rename-project", help="rename a project")
    p_rename_proj.add_argument("old", help="current project name")
    p_rename_proj.add_argument("new", help="new project name")
    p_rename_proj.add_argument("--workspace", default=None, help="workspace directory")
    p_rename_proj.set_defaults(func=cmd_rename_project)

    p_dup_proj = sub.add_parser("duplicate-project", help="duplicate a project")
    p_dup_proj.add_argument("old", help="source project name")
    p_dup_proj.add_argument("new", help="new project name")
    p_dup_proj.add_argument("--workspace", default=None, help="workspace directory")
    p_dup_proj.set_defaults(func=cmd_duplicate_project)

    p_del_proj = sub.add_parser("delete-project", help="delete a project")
    p_del_proj.add_argument("name", help="project name")
    p_del_proj.add_argument("--yes", action="store_true",
                            help="confirm deletion")
    p_del_proj.add_argument("--workspace", default=None, help="workspace directory")
    p_del_proj.set_defaults(func=cmd_delete_project)

    # model.py script workflow (load_model based; see model_cli.py)
    p_model = sub.add_parser(
        "model", help="model.py workflow: new/render/views/validate/info/export/build/doctor")
    model_sub = p_model.add_subparsers(dest="model_command", metavar="COMMAND", required=True)

    def _model_common(p):
        p.add_argument("--backend", choices=("auto", "build123d", "mesh"),
                       default=None, help="geometry backend")

    p_mnew = model_sub.add_parser("new", help="scaffold NAME/model.py")
    p_mnew.add_argument("name", help="model name (plain name, no paths)")
    p_mnew.add_argument("--dir", default=".", help="parent directory")
    p_mnew.set_defaults(func=cmd_model_new)

    p_mrender = model_sub.add_parser("render", help="render one PNG view of a model.py")
    p_mrender.add_argument("model", help="path to model.py")
    _model_common(p_mrender)
    p_mrender.add_argument("-o", "--output", required=True, help="output PNG path")
    p_mrender.add_argument("--view", choices=sorted(
        {"front", "back", "right", "left", "top", "bottom", "iso", "iso_back"}),
        default="iso", help="named view")
    p_mrender.add_argument("--az", type=float, default=None, help="camera azimuth (degrees)")
    p_mrender.add_argument("--el", type=float, default=None, help="camera elevation (degrees)")
    p_mrender.add_argument("--zoom", type=float, default=None, help="zoom factor (>1 closer)")
    p_mrender.add_argument("--distance", type=float, default=None, help="view span in mm")
    p_mrender.add_argument("--focus", default=None, help="part to center on")
    p_mrender.add_argument("--size", default="900x675", help="WIDTHxHEIGHT px")
    p_mrender.add_argument("--only", action="append", default=None,
                           help="render only this part (repeatable, comma-ok)")
    p_mrender.add_argument("--hide", action="append", default=None,
                           help="hide this part (repeatable, comma-ok)")
    p_mrender.add_argument("--highlight", action="append", default=None,
                           help="highlight PART[:COLOR] (repeatable)")
    p_mrender.add_argument("--wireframe", action="store_true", help="wireframe overlay")
    p_mrender.add_argument("--clip", default=None, help="section preview, e.g. z<12")
    p_mrender.add_argument("--bbox", action="store_true", help="draw bounding box")
    p_mrender.add_argument("--title", default=None, help="title text")
    p_mrender.add_argument("--tolerance", type=float, default=0.1,
                           help="mesh tessellation (mm)")
    p_mrender.set_defaults(func=cmd_model_render)

    p_mviews = model_sub.add_parser("views", help="3x3 contact sheet of a model.py")
    p_mviews.add_argument("model", help="path to model.py")
    _model_common(p_mviews)
    p_mviews.add_argument("-o", "--output", required=True, help="output PNG")
    p_mviews.add_argument("--size", default="1500x1100")
    p_mviews.add_argument("--only", action="append", default=None)
    p_mviews.add_argument("--hide", action="append", default=None)
    p_mviews.add_argument("--highlight", action="append", default=None)
    p_mviews.add_argument("--tolerance", type=float, default=0.1)
    p_mviews.set_defaults(func=cmd_model_views)

    p_mvalidate = model_sub.add_parser("validate", help="validate a model.py (exit 1 = fail)")
    p_mvalidate.add_argument("model", help="path to model.py")
    _model_common(p_mvalidate)
    p_mvalidate.add_argument("--json", action="store_true")
    p_mvalidate.add_argument("--strict", action="store_true",
                             help="treat warnings as failures")
    p_mvalidate.add_argument("--tolerance", type=float, default=0.1)
    p_mvalidate.set_defaults(func=cmd_model_validate)

    p_minfo = model_sub.add_parser("info", help="part summary of a model.py")
    p_minfo.add_argument("model", help="path to model.py")
    _model_common(p_minfo)
    p_minfo.add_argument("--json", action="store_true")
    p_minfo.add_argument("--tolerance", type=float, default=0.1)
    p_minfo.set_defaults(func=cmd_model_info)

    p_mbuild = model_sub.add_parser("build", help="build + summarize a model.py, optional export")
    p_mbuild.add_argument("model", help="path to model.py")
    _model_common(p_mbuild)
    p_mbuild.add_argument("-o", "--output", default=None, help="also export to this file")
    p_mbuild.add_argument("--format", choices=("stl", "step", "glb", "obj", "3mf"),
                          default=None, help="export format (inferred from -o)")
    p_mbuild.add_argument("--tolerance", type=float, default=0.1)
    p_mbuild.set_defaults(func=cmd_model_build)

    p_mexport = model_sub.add_parser("export", help="export a model.py to STL/STEP/GLB/OBJ/3MF")
    p_mexport.add_argument("model", help="path to model.py")
    _model_common(p_mexport)
    p_mexport.add_argument("-o", "--output", required=True, help="output file (or dir with --per-part)")
    p_mexport.add_argument("--format", choices=("stl", "step", "glb", "obj", "3mf"),
                           default=None, help="format (inferred from extension)")
    mode = p_mexport.add_mutually_exclusive_group()
    mode.add_argument("--fused", action="store_true", help="union all parts first")
    mode.add_argument("--per-part", action="store_true", help="one file per part")
    p_mexport.add_argument("--tolerance", type=float, default=0.1)
    p_mexport.set_defaults(func=cmd_model_export)

    p_mdoctor = model_sub.add_parser("doctor", help="environment/backend diagnostics")
    _model_common(p_mdoctor)
    p_mdoctor.add_argument("--json", action="store_true")
    p_mdoctor.set_defaults(func=cmd_model_doctor)

    # serve
    p_serve = sub.add_parser("serve", help="start live viewer server")
    p_serve.add_argument("--port", type=int, default=8765, help="port")
    p_serve.add_argument("--host", default="127.0.0.1", help="host")
    p_serve.add_argument("--background", action="store_true",
                         help="run in background")
    p_serve.add_argument("--stop", action="store_true",
                         help="stop background server")
    p_serve.add_argument("--status", action="store_true",
                         help="show server status")
    p_serve.add_argument("--status-json", action="store_true",
                         help="show server status as JSON")
    p_serve.add_argument("--open", action="store_true",
                         help="open browser")
    p_serve.add_argument("--workspace", default=None, help="workspace directory")
    p_serve.set_defaults(func=cmd_serve)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    func = getattr(args, "func", None)
    if func is None:
        parser.print_help()
        return 2
    try:
        return int(func(args))
    except KynixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        if getattr(args, "verbose", False):
            import traceback
            traceback.print_exc()
        return 2
    except FileNotFoundError as exc:
        print(f"error: file not found: {exc.filename or exc}", file=sys.stderr)
        if getattr(args, "verbose", False):
            import traceback
            traceback.print_exc()
        return 2


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
