# Local layout import inventory

The optional [offline importer](map-import.md) converted 66 of 66 level
containers on 2026-12-13. The tables summarize the local check. The original
files and the exported terrain grids are excluded from the repository and
the portable package.

Ground cells accept movement bit 1. Regions count cardinally connected
groups of those cells before placing any actors. A zero in the Starts
column means the source contains no explicit multiplayer start markers.
The importer leaves those maps without player assignments. See
`local-maps/report.json` after conversion for individual region sizes.

## Single-player layouts (51)

| Source | Grid | Starts | Oil | Ground cells | Regions |
| --- | --- | ---: | ---: | ---: | ---: |
| mute_01.lps | 64 × 64 | 0 | 1 | 2674 | 9 |
| mute_02.lps | 120 × 50 | 0 | 4 | 4241 | 20 |
| mute_03.lps | 82 × 82 | 0 | 2 | 2667 | 39 |
| mute_04.lps | 80 × 80 | 0 | 3 | 4016 | 12 |
| mute_05.lps | 94 × 74 | 0 | 3 | 4618 | 10 |
| mute_06.lps | 90 × 90 | 0 | 0 | 4226 | 32 |
| mute_07.lps | 140 × 90 | 0 | 9 | 9057 | 125 |
| mute_08.lps | 107 × 110 | 0 | 2 | 8980 | 10 |
| mute_09.lps | 104 × 114 | 0 | 2 | 8059 | 81 |
| mute_10.lps | 60 × 110 | 0 | 0 | 4193 | 11 |
| mute_11.lps | 139 × 146 | 0 | 28 | 14612 | 88 |
| mute_12.lps | 94 × 74 | 0 | 5 | 5004 | 5 |
| mute_13.lps | 104 × 104 | 0 | 5 | 5518 | 12 |
| mute_14.lps | 110 × 110 | 0 | 15 | 7039 | 41 |
| mute_15.lps | 102 × 105 | 0 | 6 | 4792 | 46 |
| mute_16.lps | 142 × 82 | 0 | 7 | 4890 | 36 |
| mute_17.lps | 140 × 140 | 0 | 13 | 10131 | 59 |
| robo_01.lps | 38 × 210 | 0 | 6 | 4169 | 5 |
| robo_02.lps | 62 × 102 | 0 | 3 | 3342 | 16 |
| robo_03.lps | 84 × 84 | 0 | 6 | 4681 | 9 |
| robo_04.lps | 114 × 84 | 0 | 7 | 6617 | 11 |
| robo_05.lps | 64 × 68 | 0 | 0 | 2038 | 37 |
| robo_06.lps | 90 × 90 | 0 | 0 | 3913 | 41 |
| robo_07.lps | 140 × 86 | 0 | 13 | 8829 | 40 |
| robo_08.lps | 72 × 112 | 0 | 7 | 2788 | 24 |
| robo_09.lps | 90 × 92 | 0 | 3 | 4574 | 14 |
| robo_10.lps | 62 × 86 | 0 | 8 | 3336 | 4 |
| robo_11.lps | 139 × 146 | 0 | 28 | 14612 | 88 |
| robo_12.lps | 103 × 90 | 0 | 5 | 4579 | 23 |
| robo_13.lps | 104 × 84 | 0 | 3 | 6009 | 25 |
| robo_14.lps | 109 × 104 | 0 | 5 | 5700 | 16 |
| robo_15.lps | 104 × 139 | 0 | 8 | 8997 | 13 |
| robo_16.lps | 100 × 100 | 0 | 2 | 6281 | 24 |
| robo_17.lps | 116 × 180 | 0 | 13 | 11055 | 50 |
| surv_01.lps | 110 × 110 | 0 | 8 | 6594 | 21 |
| surv_02.lps | 69 × 94 | 0 | 4 | 4146 | 6 |
| surv_03.lps | 94 × 112 | 0 | 8 | 6585 | 11 |
| surv_04.lps | 80 × 80 | 0 | 4 | 4073 | 23 |
| surv_05.lps | 90 × 100 | 0 | 10 | 6600 | 20 |
| surv_06.lps | 84 × 84 | 0 | 0 | 3900 | 17 |
| surv_07.lps | 122 × 62 | 0 | 1 | 3716 | 53 |
| surv_08.lps | 124 × 104 | 0 | 2 | 8464 | 37 |
| surv_09.lps | 119 × 84 | 0 | 0 | 6747 | 17 |
| surv_10.lps | 100 × 100 | 0 | 15 | 7183 | 12 |
| surv_11.lps | 116 × 180 | 0 | 13 | 11055 | 50 |
| surv_12.lps | 104 × 74 | 0 | 0 | 5266 | 12 |
| surv_13.lps | 60 × 130 | 0 | 8 | 4578 | 32 |
| surv_14.lps | 80 × 190 | 0 | 2 | 4547 | 20 |
| surv_15.lps | 154 × 104 | 0 | 6 | 3737 | 21 |
| surv_16.lps | 54 × 124 | 0 | 11 | 4564 | 10 |
| surv_17.lps | 140 × 140 | 0 | 13 | 10133 | 60 |

## Multiplayer layouts (15)

| Source | Grid | Starts | Oil | Ground cells | Regions |
| --- | --- | ---: | ---: | ---: | ---: |
| mlti_01.lpm | 110 × 110 | 8 | 18 | 9969 | 9 |
| mlti_02.lpm | 100 × 100 | 8 | 17 | 7538 | 11 |
| mlti_03.lpm | 127 × 126 | 8 | 22 | 9935 | 20 |
| mlti_04.lpm | 170 × 120 | 8 | 20 | 8925 | 42 |
| mlti_05.lpm | 160 × 160 | 8 | 30 | 17969 | 176 |
| mlti_06.lpm | 128 × 120 | 8 | 29 | 12009 | 16 |
| mlti_07.lpm | 170 × 170 | 8 | 40 | 25970 | 3 |
| mlti_08.lpm | 110 × 110 | 8 | 17 | 8004 | 11 |
| mlti_09.lpm | 110 × 110 | 8 | 21 | 8936 | 25 |
| mlti_10.lpm | 121 × 112 | 8 | 22 | 8275 | 5 |
| mlti_11.lpm | 180 × 180 | 8 | 41 | 27919 | 9 |
| mlti_12.lpm | 134 × 134 | 8 | 24 | 14053 | 13 |
| mlti_13.lpm | 137 × 134 | 8 | 23 | 13489 | 19 |
| mlti_14.lpm | 160 × 160 | 8 | 16 | 20435 | 10 |
| mlti_15.lpm | 134 × 134 | 8 | 16 | 9328 | 48 |
