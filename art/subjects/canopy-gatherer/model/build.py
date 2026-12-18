"""Build the canopy-gatherer from the shared human pattern. Run in background Blender."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools"))
from jungle_humans import build

build(__file__)
