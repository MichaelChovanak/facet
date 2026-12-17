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
| `light_direct_share` | 0.5 | 0..1 | 0 to 1 | slope direction matters more than open sky | O5 |
| `warmth_noise_scale` | 256 | m | 64 to 2048 | broader warm and cool patches | O6 |
| `river_depth` | 0.4 | m | 0.1 to 2 | deeper-looking rivers | O7 |
| `edge_blend` | 64 | m | 8 to 256 | gentler edge of the Living map | O8 |
| `brush_litter`, `brush_radius` | 0.1, 6 | m | | the test brush drops more, wider | Test tool |
| Layer colors (Subsoil, Humus, Litter, Gravel) | top and side sRGB | 0..1 | | | Placeholders |
| `sun_azimuth`, `sun_elevation` | 180, 45 | degrees | | | `sun_direction` split in two; north is -Z |

## Fauna (draft, for slice 2)

*Starting values for the [Fauna](systems/fauna.md) draft, on Claude's picks F1 to F12. Not in `assets/ecosystem/tuning.ron` until the slice is built.*

| Name | Value | Unit | Range | Raising it... | Used by |
|---|---|---|---|---|---|
| `wilding_step` | 1 | Season | 1 Season to 1 Year | coarser, faster Wilding | Epochs R1, F12 |
| `wilding_years_max` | 500 | Years | 100 to 5000 | more time to diversify | Epochs R1 |
| `range_size` | 32 | m | 16 to 128 | coarser herds, faster | Fauna R4 |
| Dial ranges | Grazer Size 10 to 400 kg, Reach 0.5 m to `graze_height` (O33), Legs 0.5 to 1.5, Brood 1 to 4, Flocking 0 to 1; Hunter Size 5 to 120 kg, Legs 0.5 to 1.5, Brood 1 to 6; Coat any color | | | | Fauna R2 |
| `size_ref` | 50 | kg | 10 to 200 | | Fauna R9, R10, R11 |
| `food_need` | Grazer 30, Hunter 55 | kg per Year per kg^0.75 | ×0.5 to ×2 | hungrier animals, fewer of them | Fauna R6 |
| `dial_upkeep` | 0.15 | × need at the top of a Dial's range | 0 to 0.5 | long legs and necks cost more | Fauna R6 |
| `drink_range` | 200 | m | 50 to 1000 | wider dry land lived in | Fauna R5 |
| `forage_moisture` | 0.6 | 0..1 | 0.3 to 1 | fewer Ranges drinkable without water | Fauna R5 |
| `meat_yield` | 0.6 | of prey mass | 0.3 to 0.9 | Hunters fed by fewer kills | Fauna R8 |
| `birth_season` | spring | Season | | | Fauna R9 |
| `breed_fed` | 0.7 | of need | 0.3 to 1 | fewer births in lean years | Fauna R9 |
| `brood_size_cost` | 0.5 | exponent | 0 to 1 | big animals breed slower | Fauna R9 |
| `adult_age` | 2 | Years at `size_ref` | 0.5 to 6 | slower generations | Fauna R10 |
| `young_mortality` | 0.1 | per Season | 0 to 0.4 | fewer young survive | Fauna R10 |
| `lifespan` | 12 | Years at `size_ref` | 4 to 40 | older herds | Fauna R11 |
| `starve_fed`, `starve_seasons` | 0.5, 2 | of need, Seasons | 0.2 to 0.8, 1 to 4 | harsher hunger | Fauna R11 |
| `hunts_per_season` | 6 | per Hunter | 1 to 30 | more predation | Fauna R12 |
| `hunt_base` | 0.3 | chance | 0.05 to 0.8 | easier kills | Fauna R12 |
| `camo_weight` | 1 | × | 0 to 3 | Coat color matters more | Fauna R12 |
| `flock_safety` | 0.5 | 0..1 | 0 to 0.9 | herds protect better | Fauna R12 |
| `prey_size_max` | 3 | × Hunter Size | 1 to 10 | Hunters take bigger prey | Fauna R12 |
| `move_rate` | 0.5 | of short-fed share per Step | 0.1 to 1 | herds move sooner | Fauna R13 |
| `climb_angle` | 40 | degrees | 25 to 60 | ridges split herds less | Fauna R13 |
| `disperse_share` | 0.3 | of young per Year | 0 to 1 | empty land filled faster | Fauna R14 |
| `founder_herds`, `founder_count` | 6, 10 | per Form, animals | 1 to 30, 2 to 50 | faster start | Fauna R15 |
| `hunter_delay` | 30 | Years | 0 to 200 | Grazers spread further first | Fauna R15 |
| `dung_share` | 0.3 | of food eaten | 0 to 0.6 | richer soil where herds feed | Fauna R16 |
| `litter_density` | 100 | kg per m³ | 30 to 300 | thinner Litter per kg | Fauna R16 (shared with Flora if it defines one) |
| `animal_mutation` | 0.02 | Dial units (0..1) per birth, before the √births scaling | 0.005 to 0.1 | faster drift | Fauna R18, O32 |
| `animal_species_distance` | 0.3 | Dial distance | 0.1 to 1 | fewer animal species | Fauna R3 |
| `animal_draw_range` | 150 | m | 50 to 400 | more animals drawn, slower | Fauna R20 |
| `hunter_ratio_target` | 20 | Grazers per Hunter | 5 to 100 | | Feel target |
| `min_animal_species_target` | 3 | species | 2 to 20 | | Slice 2 check |
| `wilding_target` | 30 | s for 300 Years of Wilding on the Living map, headless | 5 to 300 | | Slice 2 check |

## Change log

| Date | Name | From → to | Why |
|---|---|---|---|
| 2026-12-17 | `rain_mean` | 0.45 (0..1) → 0.8 m per Year | Water became a real quantity (D6, D7) |
| 2026-12-17 | `river_threshold` | 50000 → 10000 m³ per Year | Building slice 0: on `Hills`, the biggest catchments carry 20 000 to 60 000 m³ a Year at the default rain, so at 50 000 almost no River formed |
| 2026-12-17 | `bedrock_erodibility` | 0.02 → 0.002 | Building slice 0: at 0.02 channels cut bare rock about 2 m a century, slopes steepened instead of easing, and the Shaping never Settled within `shaping_years_max`; at 0.002 the 2 km map Settles after about 2000 Years |
