# Male head v03

The snout now has a broader, swept-back corner and a sloping front plane. The neck is shortened by 0.055 m at the head attachment, widened through the throat, and flared at its base. The attachment origin remains at zero. The pale throat uses consistent front-facing sectors.

Added a single swept horn pair, four pointed crest segments, three solid scale plates on each side, two small teeth, nostrils and a closed-mouth seam. All features use matte geometric forms. Horns, teeth and scales remain separately editable rigid parts.

Validation: 704 triangles in 26 mesh objects. No nonmanifold edges, loose vertices or zero-area faces found. This is a basic topology audit, not proof of intersection-free geometry. Four fixed camera renders accompany the blend. Prior blend versions and the v02 construction script are preserved.

Remaining differences: the eyes still look more graphic than the reference, the muzzle is angular, the horns are relatively long, and the cheek color transition in profile is abrupt. The new crest and scale silhouette improves species recognition but does not resolve all facial likeness issues. Keep status draft pending review. No rig or engine export is included.

Rebuild a fresh scene with build_head.py; on an existing trial scene call build_face() and add_identity(). Both functions recreate their own named components. Neck shortening applies consistently to all generated meshes. Current parameters are saved in parameters_v03.json.
