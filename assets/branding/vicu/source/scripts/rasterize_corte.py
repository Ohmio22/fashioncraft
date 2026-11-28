"""Pre-rasterise the two-tone cut (vicu-corte.svg) for the 16-32 px sizes.

The studio embeds PNGs only (no SVG renderer in its dependencies), so the cut is drawn once
here at 96 x 96 with a transparent background: three times the largest size it is shown at,
which egui's linear filter scales down without blur.

    python3 rasterize_corte.py            # writes ../../vicu-corte-96.png
Needs cairosvg (pip install cairosvg) and Pillow.
"""
import io, os, sys
import cairosvg
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SVG = os.path.join(HERE, '..', 'vicu-corte.svg')
OUT = os.path.join(HERE, '..', '..', 'vicu-corte-96.png')
SIZE = int(sys.argv[1]) if len(sys.argv) > 1 else 96

# Render at 4x and reduce with Lanczos: cleaner antialiasing on the fine ink shapes.
big = cairosvg.svg2png(url=SVG, output_width=SIZE * 4, output_height=SIZE * 4)
im = Image.open(io.BytesIO(big)).convert('RGBA').resize((SIZE, SIZE), Image.LANCZOS)
im.save(OUT, optimize=True)
print(OUT, im.size)
