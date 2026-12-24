# Steel beams between two points or along a sketch

`frame.beam` creates a single steel member between two points, or along sketch
lines and arcs. Use it for a beam, column or brace that you want to place by
itself, without drawing a frame sketch first. It does not cut, join or connect the member to its neighbours.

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

## Points that follow the model

Placed or dragged onto a sketch point, the end of a sketch line, a corner of a
body, a construction point, a crossing of an [axis grid](frame.grid.md) or the
place where two straight sketch lines cross, a point attaches itself there. A ring round the point shows it, and the panel says
**Attached**. The beam then follows when that geometry moves. Drag the point
away to free it. When the geometry is deleted, the beam reports it instead of
staying where it was.

## Beams along lines and arcs

Click a sketch line or arc instead of a start point, and the beam runs along it.
It starts at the end nearer your click; **Start at the Other End** turns it round.
Click more lines and arcs to add them. Each gets a beam of its own, with the same
settings to start with. Turn on **One Beam Along All** for a single beam, bent where
the arcs are; the curves must be clicked in order and run on smoothly from one to
the next. Splines are not supported, and a bend too tight for the profile is
refused.

All settings apply to bent beams too. **Dx** runs them on straight beyond the
curve, or cuts them back along it. **Dy** and **Dz** move the whole beam aside, so
both ends need the same values. A bent beam follows its sketch: dragging its start or
end point moves the sketch point there, as far as the sketch's constraints allow.

Connections, cuts and strength calculations are not part of this tool.
