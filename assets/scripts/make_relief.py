"""Builds the relief data of the Iran map and of the globe from ETOPO1.

    python3 assets/scripts/make_relief.py [folder for downloads]

ETOPO1 (NOAA, public domain) is resampled into two small grids of one byte per
cell, stored as Base64 text next to the code that reads them. Run it again only
to change the projection or the resolution; the result is part of the sources.

Projection: azimuthal equidistant around Tehran, with a scale that grows with
the distance, from 1:3 in the city to 1:7 far away. simulation/src/iran.rs and
desktop-app/src/shaders/common.wgsl use the same formulas.
"""

import base64
import os
import sys
import urllib.request

import numpy as np

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
EARTH = 6371.0  # km
TEHRAN = (35.70, 51.35)
ANCHOR = (52.0, -32.0)  # Tehran on the map: km north and east of its centre
SIZE = 327.68  # side of the map in km
CELLS = 512
SERVER = "https://upwell.pfeg.noaa.gov/erddap/griddap/etopo180.nc?altitude"


def fetch(folder, name, south, north, west, east, stride):
    path = os.path.join(folder, name)
    if not os.path.exists(path):
        area = f"[({south}):{stride}:({north})][({west}):{stride}:({east})]"
        url = SERVER + area.replace("[", "%5B").replace("]", "%5D")
        urllib.request.urlretrieve(url, path)
    rows = (north - south) * 60 // stride + 1
    columns = (east - west) * 60 // stride + 1
    with open(path, "rb") as f:
        data = f.read()
    # NetCDF-3 stores the last variable as big-endian integers at the end.
    size = rows * columns * 2
    pad = -size % 4
    grid = np.frombuffer(data[len(data) - size - pad : len(data) - pad], ">i2")
    return grid.reshape(rows, columns).astype(float)


def sample(grid, south, west, step, lat, lon):
    y = np.clip((lat - south) / step, 0, grid.shape[0] - 1.001)
    x = np.clip((lon - west) / step, 0, grid.shape[1] - 1.001)
    i, j = y.astype(int), x.astype(int)
    v, u = y - i, x - j
    return (grid[i, j] * (1 - u) + grid[i, j + 1] * u) * (1 - v) + (grid[i + 1, j] * (1 - u) + grid[i + 1, j + 1] * u) * v


def blur(grid, passes):
    for _ in range(passes):
        p = np.pad(grid, 1, mode="edge")
        grid = (p[:-2, 1:-1] + 2 * p[1:-1, 1:-1] + p[2:, 1:-1]) / 4
        p = np.pad(grid, 1, mode="edge")
        grid = (p[1:-1, :-2] + 2 * p[1:-1, 1:-1] + p[1:-1, 2:]) / 4
    return grid


def geographic(north, east):
    """Latitude and longitude of a map position in km."""
    n, e = north - ANCHOR[0], east - ANCHOR[1]
    r = np.hypot(n, e)
    angle = (3 * r + 4 * r**2 / (r + 40)) / EARTH
    azimuth = np.arctan2(e, n)
    lat0, lon0 = np.radians(TEHRAN)
    lat = np.arcsin(np.sin(lat0) * np.cos(angle) + np.cos(lat0) * np.sin(angle) * np.cos(azimuth))
    lon = lon0 + np.arctan2(np.sin(azimuth) * np.sin(angle) * np.cos(lat0), np.cos(angle) - np.sin(lat0) * np.sin(lat))
    return np.degrees(lat), np.degrees(lon)


def encode(metres):
    """One byte: 0..40 below the sea, then finer steps near sea level."""
    land = 41 + np.sqrt(np.clip(metres, 0, 5700) / 5700) * 214
    sea = 40 - np.sqrt(np.clip(-metres, 0, 6400) / 6400) * 40
    return np.where(metres > 0, land, sea).round().astype(np.uint8)


def store(path, grid):
    text = base64.b64encode(grid.tobytes()).decode()
    with open(os.path.join(ROOT, path), "w", encoding="ascii") as f:
        for i in range(0, len(text), 120):
            f.write(text[i : i + 120] + "\n")


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    fine = fetch(folder, "etopo-iran.nc", 18, 46, 36, 74, 1)
    cell = SIZE / CELLS
    axis = (np.arange(CELLS) + 0.5) * cell - SIZE / 2
    north, east = np.meshgrid(axis, axis, indexing="ij")  # row 0 is the south
    lat, lon = geographic(north, east)
    # Average over a map cell, which covers more ground far from Tehran.
    levels = [fine, blur(fine, 2), blur(fine, 6)]
    metres = [sample(g, 18, 36, 1 / 60, lat, lon) for g in levels]
    r = np.hypot(north - ANCHOR[0], east - ANCHOR[1])
    metres = np.where(r < 25, metres[0], np.where(r < 70, metres[1], metres[2]))
    # The Caspian shore lies 28 m below the ocean; the game has one sea level.
    caspian = (lat > 36.3) & (lon > 48.6) & (lon < 55.0)
    metres = np.where(caspian & (metres < 120), metres + 28 * np.clip((120 - metres) / 120, 0, 1), metres)
    print("relief", metres.min(), metres.max(), "latitudes", lat.min(), lat.max(), "longitudes", lon.min(), lon.max())
    store("crates/simulation/src/iran_relief.b64", encode(metres))

    world = fetch(folder, "etopo-world.nc", -90, 90, -180, 180, 10)
    world = blur(world, 1)
    lat = 90 - (np.arange(256) + 0.5) * 180 / 256  # row 0 is the north
    lon = (np.arange(512) + 0.5) * 360 / 512 - 180
    lat, lon = np.meshgrid(lat, lon, indexing="ij")
    store("crates/desktop-app/src/earth.b64", encode(sample(world, -90, -180, 1 / 6, lat, lon)))


if __name__ == "__main__":
    main()
