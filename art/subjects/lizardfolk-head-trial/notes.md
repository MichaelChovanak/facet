# Head trial modeler notes

- Dimensions: skull approximately 0.29 m wide, 0.36 m deep; head and neck reach 0.40 m above attachment. These are working dimensions, not an accepted anatomical standard.
- Palette: skin #3D754D, pale jaw and sclera #D9C9A0, amber iris #C18A45, pupil #42484B, eyelid green #326440. Matte, flat faces, no textures.
- Breakdown (v02): skull is a custom connected faceted cage around sockets, with a continuous pale cheek/jaw band; neck is a ten-sided limb; eye inserts are closed polygon lenses. The face needs custom band outlines rather than a stock ellipsoid alone. See review_v02.md for current gaps.
- Joints: static head study, EMPTY_NeckAttach at origin for future rigid head joint. No deformation rig.
- Must keep: broad blunt snout, large forward-readable eyes, pale full jaw.
- Variation: defer until the base face matches. Do not derive female proportions from this unapproved checkpoint.
- Rebuild: execute build_head.py in Blender for a fresh scene; if the trial scene exists, import its functions and call build_face(). add_identity() is an unvalidated draft and is deliberately not executed.
