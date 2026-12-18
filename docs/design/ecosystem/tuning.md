# Tuning

*Rough starting values. Code loads these from a reloadable data file: `assets/ecosystem/tuning.ron` (the game reloads it when it changes; `--living-tuning PATH` reads another).*

| Name | Value | Unit | Range | Raising it... | Used by |
|---|---|---|---|---|---|
| `living_map_size` | 2048 | m | 512 to 8192 | bigger world, slower history | Ground R1 |
| `cell_size` | 2 | m | 1 to 8 | coarser ground, faster | Ground R1 |
| `soil_depth_flat` | 1.5 | m | 0.3 to 5 | deeper starting soil | Ground R2 |
| `soil_slope_limit` | 35 | degrees | 15 to 50 | steeper slopes keep soil | Ground R2 |
| `snow_line` | 70 | m | 30 to 150 | less snow | Ground R2 |
| Layer table | Bedrock: fertility 0, capacity 0, erodibility 0.02. Subsoil: 0.2, 0.2, 0.5. Topsoil: 0.6, 0.35, 0.7. Humus: 1.0, 0.6, 0.6. Litter: 0.3, 0.4, 0.9. Sand: 0.1, 0.1, 1.0. Gravel: 0.05, 0.1, 0.4 | 0..1 each | | | Ground R3 |
| `rain_mean` | 0.8 | m per Year | 0.2 to 3 | wetter world, more rivers | Ground R5 |
| `rain_spread` | 0.4 | m per Year | 0 to 1 | stronger wet and dry sides | Ground R5 |
| `stream_threshold` | 2000 | m³ per Year | 200 to 20000 | fewer streams | Ground R7 |
| `river_threshold` | 10000 | m³ per Year | 5000 to 500000 | fewer rivers | Ground R7 |
| `shore_range` | 8 | m | 2 to 30 | wider wet banks | Ground R9 |
| `evaporation` | 0.4 | m per Year at 15 °C | 0 to 1.5 | drier world | Ground R10 |
| `carry_rate` | 0.01 | | 0.001 to 0.1 | faster carving | Ground R11 |
| `bedrock_erodibility` | 0.002 | | 0 to 0.1 | deeper gorges | Ground edge cases; it is used for Bedrock instead of the Layer table's value |
| `talus_angle` | 38 | degrees | 25 to 50 | steeper loose slopes hold | Ground R12 |
| `shaping_step` | 10 | Years | 1 to 100 | faster, coarser Shaping | Epochs R1 |
| `shaping_years_max` | 5000 | Years | 500 to 50000 | more carving if it hasn't settled | Epochs R1 |
| `shaping_settle` | 0.01 | m per century, mean | 0.001 to 0.1 | ends the Shaping sooner | Epochs R3 |
| `greening_step` | 1 | Years | 0.25 to 5 | faster, coarser Greening | Epochs R1 |
| `greening_years_max` | 1000 | Years | 100 to 10000 | more time to diversify | Epochs R1 |
| `species_settle` | 2 | species per century | 0 to 10 | ends the Greening sooner | Epochs R3 |
| `settle_window` | 20 | Steps | 5 to 100 | slower to call an Epoch settled | Epochs R3 |
| `life_erosion_scale` | 0.05 | × | 0 to 1 | land changes more during the Greening | Epochs R1, D10 |
| `litter_to_humus` | 0.3 | per Year | 0.05 to 0.8 | faster forest floor | Ground R14 |
| `humus_to_topsoil` | 0.02 | per Year | 0.005 to 0.1 | faster deep soil | Ground R14 |
| `cover_protection` | 0.9 | 0..1 | 0.5 to 1 | plants hold soil better | Ground R15 |
| `sun_direction` | south, 45° up | direction | | moves shaded faces | Ground R17 |
| `horizon_range` | 60 | m | 20 to 200 | darker deep valleys | Ground R17 |
| `relight_change` | 0.5 | m | 0.1 to 2 | less relighting | Ground R17 |
| `sea_warmth` | 18 | °C | 5 to 30 | warmer world | Ground R18 |
| `lapse_rate` | 0.0065 | °C per m | 0.004 to 0.01 | colder peaks | Ground R18 |
| `warmth_noise` | 1.5 | °C | 0 to 4 | more local variety | Ground R18 |
| `min_layer` | 0.02 | m | 0.005 to 0.1 | fewer thin layers kept | Ground edge cases |
| `remesh_budget` | 2 | chunks per frame | 1 to 8 | faster visible change, more stutter | Ground R21 |
| `shaping_target` | 60 | s for the Shaping of the Living map, headless | 10 to 600 | | Slice 0 check |
| `headless_target` | 30 | s for 300 Years of life on the Living map | 5 to 300 | | Slice 1 check |

## Provisional (added while building slice 0)

*Each is the fallback of an open question in [decisions](decisions.md#open); they live in the same data file.*

| Name | Value | Unit | Range | Raising it... | Open question |
|---|---|---|---|---|---|
| `topsoil_share` | 0.5 | 0..1 | 0.1 to 0.9 | more Topsoil, less Subsoil at the start | O3 |
| Snow in the Layer table | fertility 0, capacity 0, erodibility 0.02 | | | | O2 |
| `lake_min_depth` | 0.25 | m | 0.05 to 1 | fewer, deeper Lakes | O4 |
| `carve_depth` | 2 | m | 0 to 10 | rivers cut through higher dams; fewer Lakes along them (0: no cutting) | O32 |
| `carve_grade` | 0.01 | m per Column | 0.001 to 0.1 | steeper cuts | O32 |
| `light_direct_share` | 0.5 | 0..1 | 0 to 1 | slope direction matters more than open sky | O5 |
| `warmth_noise_scale` | 256 | m | 64 to 2048 | broader warm and cool patches | O6 |
| `river_depth` | 0.4 | m | 0.1 to 2 | deeper-looking rivers | O7 |
| `edge_blend` | 64 | m | 8 to 256 | gentler edge of the Living map | O8 |
| `brush_litter`, `brush_radius` | 0.1, 6 | m | | the test brush drops more, wider | Test tool |
| Layer colors (Subsoil, Humus, Litter, Gravel) | top and side sRGB | 0..1 | | | Placeholders |
| `sun_azimuth`, `sun_elevation` | 180, 45 | degrees | | | `sun_direction` split in two; north is -Z |

## Fauna: soil life (draft, for slice 1b)

*Starting values for the [Fauna](systems/fauna.md) draft, on Claude's picks F1 to F8. Not in `assets/ecosystem/tuning.ron` until built. Rough: a well-fed forest Colony should eat a Year's leaf fall within one to three Years.*

| Name | Value | Unit | Range | Raising it... | Used by |
|---|---|---|---|---|---|
| `colony_max` | 50 | g per m² | 5 to 500 | more Decomposers where food is rich | Fauna R1, R6 |
| `colony_min` | 0.01 | g per m² | 0.001 to 0.1 | Colonies die out sooner | Fauna R7 |
| `active_moisture_min`, `active_moisture` | 0.15, 0.5 | Moisture | 0 to 0.5, 0.3 to 1 | drier ground stays dead longer | Fauna R3 |
| `active_warmth_min`, `active_warmth` | 0, 15 | °C | −5 to 8, 8 to 25 | cold ground stays dead longer | Fauna R3 |
| `drowned_activity` | 0.1 | 0..1 | 0 to 0.5 | more decay under water | Fauna R3 |
| `eat_rate` | 20 | g of Litter per g of Colony per Year | 5 to 100 | faster decay | Fauna R4 |
| `litter_density` | 100 | kg per m³ | 30 to 300 | more food per cm of Litter | Fauna R4 |
| `growth_yield` | 0.1 | g of Colony per g eaten | 0.02 to 0.3 | Colonies grow faster | Fauna R6 |
| `upkeep` | 1.5 | per Year at full activity | 0.3 to 5 | Colonies need more food | Fauna R6 |
| `dormant_upkeep` | 0.1 | per Year | 0 to 0.5 | dry spells kill more | Fauna R6, R8 |
| `creep_share` | 0.1 | of a Colony per Year | 0 to 0.5 | faster spread | Fauna R9 |
| `creep_climb` | 1 | m | 0.2 to 4 | climbs steeper ground | Fauna R9 |
| `drift_share` | 0.05 | of a Colony per Year | 0 to 0.3 | rivers seed further | Fauna R10 |
| `founder_colonies`, `founder_colony` | 20, 5 | Columns, g per m² | 1 to 200, 0.5 to 50 | faster colonization | Fauna R11 |
| `decay_check_years` | 5 | Years | | | Slice 1b check |
| `litter_decay_bare` | 0.01 | per Year | 0 to 0.05 | more crumbling with no slimes | Fauna R12 (replaces `litter_to_humus` in Ground R14, D13: no bacteria) |
| `decomposer_draw_range` | 40 | m | 10 to 120 | more slimes drawn, slower | Fauna R16 |
| `colony_per_slime`, `slimes_per_column` | 2, 8 | g per m², slimes | | more slimes drawn | Fauna R16 |

## Change log

| Date | Name | From → to | Why |
|---|---|---|---|
| 2026-12-17 | `rain_mean` | 0.45 (0..1) → 0.8 m per Year | Water became a real quantity (D6, D7) |
| 2026-12-17 | `river_threshold` | 50000 → 10000 m³ per Year | Building slice 0: on `Hills`, the biggest catchments carry 20 000 to 60 000 m³ a Year at the default rain, so at 50 000 almost no River formed |
| 2026-12-17 | `carve_depth`, `carve_grade` | new: 2 m, 0.01 m per Column | Michael saw rivers as rows of holes; channels now cut through low dams (O32) |
| 2026-12-17 | `bedrock_erodibility` | 0.02 → 0.002 | Building slice 0: at 0.02 channels cut bare rock about 2 m a century, slopes steepened instead of easing, and the Shaping never Settled within `shaping_years_max`; at 0.002 the 2 km map Settles after about 2000 Years |
