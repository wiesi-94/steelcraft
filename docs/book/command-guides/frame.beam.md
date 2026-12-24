# Steel beams between two points

`frame.beam` creates a single steel member between two points of its own. Use it
for a beam, column or brace that you want to place by itself, without drawing a
frame sketch first. It does not cut, join or connect the member to its neighbours.

Start **Steelwork > Create > Steel Beam**, click the start point and then the end point. The start point
is shown in yellow and the end point in pink; drag either one to move that end.
Under **General**, give the beam a name and choose its catalogue profile, steel
grade, finish and class. Edit Feature restores these values.

The beam runs from start to end. Its own x axis follows the beam, y points to the
left as seen from the start towards the end, and z points up. Point coordinates are
in millimetres, and default lengths are millimetres too.

**Position** places the section relative to the line between the two points.

- **On Plane**: **Left** or **Right** puts the whole section on that side of the
  line, and **Middle** centres it on the line. The offset moves it further out on
  the chosen side; with **Middle**, a positive offset moves it to the left.
- **At Depth**: **Behind** puts the section below the line, **Front** above it, and
  **Middle** centres it. The offset moves it further the same way; with **Middle**,
  a positive offset moves it up.
- **Rotation**: **Top** keeps the web upright. **Front**, **Below** and **Back**
  turn the section by 90, 180 and 270 degrees. The rotation angle is added to
  this turn.

**End Offset** moves each end of the beam separately: **Dx** along the beam, **Dy**
to its left and **Dz** up. The two points stay where you put them, so a positive
start Dx shortens the beam at the start and a positive end Dx lengthens it at
the end.

The steel grade sets the density. The class, from 0 to 14, sets the display colour
only. Under **Numbering Series**, the part and assembly prefixes and start numbers
are saved with the beam, but nothing is numbered yet.

The points are fixed coordinates. They are not attached to other geometry, so the
beam does not follow when something nearby moves. Connections, cuts and strength
calculations are not part of this tool.
