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


## Flora and Genome (drafted 2026-12-17)

*Drafted with the [Flora](systems/flora.md) and [Genome](systems/genome.md) specs (C11): rough starting values, provisional like the rules. They sit in the `greening` section of the data file (the Greening is the first Epoch they change), except the looks, in `present`.*

### Forms

| Form | `max_height` m | `crown_ratio` | `crown_density` | `max_age` Years | `mature_years` | `growth` m/Year | `light_need` | `water_need` | `fertility_need` | `root_depth` m | `warmth_opt` °C | `warmth_width` °C | `seed_count` | `seed_range` m | `leaf_mass` kg/m² | `wood_mass` kg/m³ |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Grass | 0.5 | | 0 | | 1 | | 0.6 | 0.3 | 0.2 | 0.1 | 17 | 8 | (`grass_seeds`) | 6 | 0.3 | 0 |
| Flower | 1.0 | 0.3 | 0.3 | 6 | 1 | 0.6 | 0.3 | 0.35 | 0.3 | 0.15 | 17 | 8 | 20 | 10 | 0.2 | 0.2 |
| Bush | 2.5 | 0.5 | 0.6 | 30 | 4 | 0.4 | 0.4 | 0.4 | 0.3 | 0.3 | 17 | 6 | 6 | 8 | 0.5 | 3 |
| Tree | 20 | 0.3 | 0.8 | 250 | 15 | 0.5 | 0.4 | 0.45 | 0.3 | 0.5 | 17 | 7 | 8 | 20 | 0.6 | 0.5 |
| Vine | 0.6 (as a creeper) | 1.0 | 0.5 | 60 | 3 | 1.0 | 0.6 | 0.45 | 0.3 | 0.3 | 18 | 6 | 8 | 15 | 0.4 | 0.5 |

Raising `max_height` makes that Form taller; `crown_density` darkens what grows under it; `light_need`, `water_need`, `fertility_need` and `root_depth` narrow where it grows; `warmth_width` widens it; `seed_count` and `seed_range` spread it faster.

### Life

| Name | Value | Unit | Range | Raising it... | Used by |
|---|---|---|---|---|---|
| `strata` | 0.5, 3, 10 | m | | moves the height bands crowns shade in | Flora R6 |
| `rain_water` | 0.5 | share of rain over `rain_mean` | 0 to 1 | drier ground greens | Flora R7, D15 |
| `rock_soil`, `rock_fertility` | 0.05 m, 0.1 | m, 0..1 | 0 to 0.2, 0 to 0.3 | pioneers take rock faster | Flora R8, D15 |
| `water_supply` | 1.0 | water need per Column | 0.3 to 3 | less competition for water | Flora R7 |
| `growth` scale | per Form | m per Year | | | Flora R10 |
| `grass_growth` | 0.5 | per Year | 0.1 to 1 | meadows close faster | Flora R11 |
| `grass_dieback` | 0.3 | per Year | 0.05 to 1 | grass retreats faster when stressed | Flora R11 |
| `grass_min_cover` | 0.02 | 0..1 | 0.005 to 0.1 | thin grass vanishes sooner | Flora R11 |
| `grass_seeds` | 6 | per Year at full cover | 0.5 to 10 | grass spreads faster | Flora R16 |
| `far_seeds` | 0.05 | share of seeds | 0 to 0.2 | faster colonization, less isolation | Flora R16, decisions O42 |
| `far_range` | 400 | m | 50 to 2000 | seeds reach further | Flora R16, decisions O42 |
| `grass_start` | 0.1 | 0..1 | 0.02 to 0.5 | a new Sward starts thicker | Flora R19, R20 |
| `hard_vigor`, `hard_years` | 0.15, 3 | 0..1, Years | 0.05 to 0.4, 1 to 10 | plants starve sooner | Flora R12 |
| `base_mortality` | 0.005 | per Year | 0 to 0.05 | more random deaths, more gaps | Flora R12 |
| `seedling_height` | 1.0 | m | 0.3 to 3 | seedlings stay fragile longer | Flora R12 |
| `seedling_mortality` | 0.3 | per Year at vigor 0 | 0 to 1 | fewer seedlings survive shade | Flora R12 |
| `sprout_height` | 0.3 | m | 0.05 to 1 | | Flora R18 |
| `establish` | 0.5 | 0..1 | 0.05 to 1 | more seeds take | Flora R18, R19 |
| `leaf_litter` | 0.003 | m per Year under a full crown | 0.0005 to 0.01 | faster forest floor | Flora R13 |
| `deadwood_litter` | 0.002 | m per m of height | 0 to 0.01 | | Flora R13 |
| `root_cover` | 0.7 | 0..1 | 0.3 to 1 | woods hold soil better | Flora R14 |
| `fire_rate` | 0.05 | fires per km² of land per Year | 0 to 1 | more fires, more meadow | Flora R20 |
| `fire_dryness` | 0.35 | Moisture | 0.1 to 0.6 | more of the land can burn | Flora R20 |
| `fire_spread` | 0.35 | 0..1 | 0.2 to 1 | bigger fires | Flora R20 |
| `fire_kill`, `fire_kill_tall`, `fire_tall` | 0.9, 0.2, 6 | chance, chance, m | | | Flora R20 |
| `graze_height` | 2 | m | 0.5 to 5 | more leaf counts as in reach | Flora R24, R25 |
| `vine_reach` | 0.9 | share of the host Tree's height | 0.3 to 1 | Vines climb higher | Flora R29, D16 |
| `variants` | 3 to 6 per Form, 21 in all (see `tuning.ron`) | 10-Dial vectors | 1 to 8 per Form | more founder Species from Year 0 | Flora R22, D14 |
| `founders_per_variant` | 8 | | 1 to 20 | | Flora R22 |
| `founder_vigor`, `founder_tries` | 0.3, 200 | 0..1, tries | | founders start in better spots | Flora R22 |
| `founder_spread` | 0.05 | Dial, around the variant | 0 to 0.5 | founders differ more | Flora R22 |
| `greening_ground_years` | 25 | Years | 1 to 50 | erosion updates less often in the Greening | Decisions O21 |
| `greening_years_min` | 300 | Years | 0 to 1000 | the Greening runs longer before it may settle | Epochs R3, decisions O43 |
| `share_settle` | 0.02 | share of land per century | 0.005 to 0.1 | the Greening ends sooner | Epochs R3, decisions O25 |

### Genome

| Name | Value | Unit | Range | Raising it... | Used by |
|---|---|---|---|---|---|
| `mate_range` | 30 | m | 5 to 200 | populations mix more, split less | Genome R4 |
| `mutation_rate` | 0.2 | per Dial per newborn | 0.01 to 0.5 | faster drift | Genome R6 |
| `mutation_size` | 0.08 | Dial | 0.01 to 0.2 | bigger jumps | Genome R6 |
| `species_check` | 10 | Years | 1 to 50 | | Genome R8 |
| `split_rounds` | 5 | | 1 to 20 | | Genome R8 |
| `species_distance` | 0.2 | Dial distance | 0.05 to 0.5 | fewer, broader Species | Genome R8, D2 |
| `min_species_pop` | 30 | members | 5 to 500 | fewer small Species | Genome R8 |
| `min_species_target` | 10 | Species alive after 300 Years, founders included | 3 to 50 | | Slice 1 check, O44 |
| `min_born_species` | 3 | Species born by Mutation, alive after 300 Years | 1 to 20 | | Slice 1 check, O44 |
| `stature_min` | 0.5 | × | 0.2 to 0.9 | narrower range of heights | Genome Plant Dials |
| `stature_water` | 0.4 | + × need | 0 to 1 | tall costs more water | Genome Plant Dials |
| `leaf_shade` | 0.5 | × | 0 to 0.9 | big leaves cope better with shade | Genome Plant Dials |
| `leaf_water` | 0.5 | + × need | 0 to 1 | big leaves cost more water | Genome Plant Dials |
| `leaf_warmth` | 0.8 | × | 0 to 1.5 | leaf size matters more for Warmth | Genome Plant Dials |
| `wax_water` | 0.5 | × | 0 to 0.9 | wax saves more water | Genome Plant Dials |
| `wax_growth` | 0.4 | × | 0 to 0.9 | wax slows growth more | Genome Plant Dials |
| `seed_reserve` | 0.5 | + factor | 0 to 1 | big seeds establish better | Genome Plant Dials |
| `seed_count_spread` | 0.8 | × | 0 to 0.95 | seed size changes seed count more | Genome Plant Dials |

### Looks (Present section)

| Name | Value | Used by |
|---|---|---|
| `plant_colors.leaves` | 8 leaf colours spaced along `hue` (yellow to purple), blended into 16 hues (placeholder sRGB) | Genome Plant Dials, Flora R26, R28, D16 |
| `plant_colors.waxy`, `wax_blend` | grey-blue, 0.55: the `wax` Dial shades leaves toward it in 4 steps | Genome Plant Dials, D16 |
| `plant_colors.bloom` | 8 flower and fruit colours, blended into 16 | Genome Plant Dials |
| `plant_colors.bark` | 5 bark colours, pale to near black, blended into 8 | Genome Plant Dials, D16 |
| `drawn_sizes` | 6 heights a Plant is drawn at, between a seedling and its maximum | Flora R27 |
| `look_leaf` | 0.7 to 1.3: leaf clump scale at `leaf` 0 and 1 | Flora R26 |
| `look_fruits`, `look_fruit_size` | 8 to 2 fruits, 0.12 to 0.3 m, at `seed` 0 and 1, on a mature crown only | Flora R26 |
| `grass_shown` | 0.3: Sward cover from which a Column shows as grass, not bare soil | Flora R28 |
| `grass_tufts` | 0.6: share of shown grass Columns that also grow a tuft | Flora R28, D16 |

## Change log

| Date | Name | From → to | Why |
|---|---|---|---|
| 2026-12-17 | `rain_mean` | 0.45 (0..1) → 0.8 m per Year | Water became a real quantity (D6, D7) |
| 2026-12-17 | `river_threshold` | 50000 → 10000 m³ per Year | Building slice 0: on `Hills`, the biggest catchments carry 20 000 to 60 000 m³ a Year at the default rain, so at 50 000 almost no River formed |
| 2026-12-17 | `carve_depth`, `carve_grade` | new: 2 m, 0.01 m per Column | Michael saw rivers as rows of holes; channels now cut through low dams (O32) |
| 2026-12-17 | `bedrock_erodibility` | 0.02 → 0.002 | Building slice 0: at 0.02 channels cut bare rock about 2 m a century, slopes steepened instead of easing, and the Shaping never Settled within `shaping_years_max`; at 0.002 the 2 km map Settles after about 2000 Years |
| 2026-12-17 | `grass_seeds`, `establish`, `seedling_mortality`, `far_seeds` | 2 → 6, 0.3 → 0.5, 0.5 → 0.3, 0.02 → 0.05 | Building slice 1, seed 7: from a few founders, much of the land was still bare after 300 Years |
| 2026-12-17 | broadleaf `water_need` | (draft) → 0.45 | Building slice 1: Broadleaf died out by Year 44 on seed 7 |
| 2026-12-17 | `founders_per_form`, `founder_spread` | 8 per Form, 0.1 → `variants` (3 per Form) × `founders_per_variant` 8, 0.05 | D14: an authored starting palette, each variant its own founder Species |
| 2026-12-17 | `mutation_rate`, `mutation_size` | 0.1, 0.05 → 0.2, 0.08 | Building slice 1, seed 7: at the old values the widest two-means gap after 300 Years was about 0.05, a third of `species_distance`, so no Species was ever born. With these and O45, 7 Species are born by Year 300 and the count levels off at 22 from Year 210. (`species_distance` 0.1 gave 207 born, still climbing; `mutation_rate` 0.1 or 0.15 with smaller steps gave 1) |
| 2026-12-17 | `greening_ground_years` | 10 → 25 Years | Building slice 1: with channel carving added (O32), the Greening's erosion took about 19 s of 92 on seed 7; life erodes at `life_erosion_scale` (0.05), so 25 Years of it barely moves the ground between updates |
| 2026-12-17 | `fire_spread` | 0.6 → 0.35 | With D15 nearly all land has fuel, and at 0.6 one fire burned half the map; at 0.35 fires stay a few Columns to a few hundred |
| 2026-12-17 | Forms, `variants`, plant colours | Grass, Shrub, Broadleaf, Pine, Palm with 3 variants each and 4 tones → Grass, Flower, Bush, Tree, Vine with 21 variants of 10 Dials; 16 hues × 4 wax shades, 16 blooms, 8 barks | D16: Michael wants generic archetypes whose Species evolve visibly apart. The Tree row starts from the old Broadleaf's numbers; Flower and Vine are new |
| 2026-12-17 | `vine_reach`, `grass_tufts` | new: 0.9, 0.6 | D16: Vines climb Trees (R29); grass is drawn as tufts (R28) |
| 2026-12-17 | flower `light_need`, `seed_count`; bush `max_age` | 0.55, 12; 40 → 0.3, 20; 30 | D16, seed 7: Flowers peaked near Year 75 and died out by Year 275 as Bushes closed over 74% of the land; with these, 35 000 Flowers live at Year 300 and Trees double |
| 2026-12-17 | `species_distance` | 0.15 → 0.2 | D16: with 10 Dials, five of them free to drift, 0.15 split off 114 Species by Year 300 (106 of them short-lived Flowers) and the count was still climbing; at 0.2, 27 alive (7 born), level from Year 210 |
