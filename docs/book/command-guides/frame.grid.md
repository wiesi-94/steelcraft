# Axis grids

`frame.grid` lays out a building's axes: labelled lines at given places in X and Y,
repeated on every level. Steel beams snap to where the lines cross and follow when
the grid changes. The grid is construction geometry, so it adds no body and no weight.

Start **Steelwork > Create > Axis Grid**. The grid is shown while you type.

- **Spacing** (X and Y): distances in millimetres, separated by spaces. The first
  is measured from the origin, each other one from the line before. `0 3*6000 4500`
  gives lines at 0, 6000, 12000, 18000 and 22500. Use a point for decimals.
- **Heights** (Z): the levels, each measured from the origin, such as `0 4000 8000`.
- **Labels**: one word for each line, separated by spaces. Lines without one count
  up, 1, 2, 3 in X and A, B, C in Y; a level is called by its height, such as `+4000`.
  No two lines of one direction can have the same label.
- **Extension Before** and **Extension After**: how far the lines running in that
  direction go on beyond the outer lines. In Z they lengthen the upright line that
  carries the level labels.
- **Origin**: where the grid is measured from.
- **Magnetic**: beam points that you place on the grid attach to it. Turned off, they
  only snap there and stay where they are when the grid changes. Points that are
  already attached stay attached.
- **Colour**: of the lines.

Edit Feature restores these values. An attached beam point remembers the labels of
its lines and level, not their numbers, so it stays on its axis when you change the
spacing or insert a line. When you only rename lines, the beams follow the new names.
If its line is deleted, the beam reports it.

The grid's eye in the browser's Construction folder hides it, and a sketch can be
placed on its plane at the origin. Radial grids, turned grids and single lines added
between others are not available yet.
