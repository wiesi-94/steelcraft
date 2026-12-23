//! A steel beam is saved as its own feature type, `steel_beam`, with its two points, section,
//! grade, class, numbering, position and end offsets. Older designs have none and mean what they
//! did. The previous release warns about the newer format, keeps the feature as it was written
//! and builds no body for it. Steel grades are material names: a release without a grade reads
//! a body assigned to it as the default material.
