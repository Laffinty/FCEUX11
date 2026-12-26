# FCEUX11 — mapper 全量 Rust 迁移 · P0 逐板矩阵

> **生成物**：由 `scripts/mapper_audit/mapper_legacy_audit.py` 生成，请勿手工编辑。
> 重新生成：`python scripts/mapper_audit/mapper_legacy_audit.py --out build/mapper_audit`
> 口径与字段含义见该脚本头部注释 + 主计划 §一。
> 分母 = **已注册 legacy Init**（iNES + UNIF 两面），不含 Rust 后端，不含未注册 legacy Init。

| 面 | 键 | Init | 板文件 | 档 | IRQ | 钩子纯净 | 音频 | 外设 | handler | cells | plan | 锚 |
|---|---|---|---|---|---|---|---|---:|---:|---:|---|
| ines | 1 | `Mapper1_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| ines | 5 | `Mapper5_Init` | `mmc5.cpp` | **C** | none | - | MMC5 | - | 7 | 8 | 0 | byte-diff:mmc5, bin:mmc5, savestate |
| ines | 6 | `Mapper6_Init` | `ffe.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 0 | byte-diff:mapper6, bin:mapper6 |
| ines | 9 | `Mapper9_Init` | `mmc2and4.cpp` | **C** | none | - | - | - | 3 | 3 | 0 | **无锚** |
| ines | 10 | `Mapper10_Init` | `mmc2and4.cpp` | **C** | none | - | - | - | 3 | 3 | 0 | **无锚** |
| ines | 15 | `Mapper15_Init` | `15.cpp` | **B** | none | - | - | - | 3 | 3 | 1 | byte-diff:mapper15, bin:mapper15 |
| ines | 16 | `Mapper16_Init` | `bandai.cpp` | **C** | cpu-tick | pure | - | eeprom,barcode | 6 | 6 | 1 | byte-diff:bandai, bin:bandai |
| ines | 17 | `Mapper17_Init` | `ffe.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 0 | byte-diff:mapper17, bin:mapper17 |
| ines | 18 | `Mapper18_Init` | `18.cpp` | **C** | cpu-tick | pure | - | - | 5 | 3 | 0 | byte-diff:mapper18, bin:mapper18 |
| ines | 19 | `Mapper19_Init` | `n106.cpp` | **C** | cpu-tick | pure | N106 | - | 8 | 5 | 0 | byte-diff:mapper19, bin:mapper19 |
| ines | 21 | `Mapper21_Init` | `vrc2and4.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 1 | byte-diff:vrc2and4, bin:vrc2and4, savestate |
| ines | 22 | `Mapper22_Init` | `vrc2and4.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 1 | byte-diff:vrc2and4, bin:vrc2and4, savestate |
| ines | 23 | `Mapper23_Init` | `vrc2and4.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 1 | byte-diff:vrc2and4, bin:vrc2and4, savestate |
| ines | 24 | `Mapper24_Init` | `vrc6.cpp` | **C** | cpu-tick | pure | VRC6 | - | 4 | 3 | 0 | byte-diff:vrc6, bin:vrc6, savestate, wav:vrc6 |
| ines | 25 | `Mapper25_Init` | `vrc2and4.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 1 | byte-diff:vrc2and4, bin:vrc2and4, savestate |
| ines | 26 | `Mapper26_Init` | `vrc6.cpp` | **C** | cpu-tick | pure | VRC6 | - | 4 | 3 | 0 | byte-diff:vrc6, bin:vrc6, savestate, wav:vrc6 |
| ines | 27 | `UNLCC21_Init` | `mihunche.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper27 |
| ines | 28 | `Mapper28_Init` | `28.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | byte-diff:mapper28, bin:mapper28 |
| ines | 30 | `UNROM512_Init` | `unrom512.cpp` | **C** | none | - | - | flash,cfi | 3 | 10 | 0 | byte-diff:mapper30 |
| ines | 31 | `Mapper31_Init` | `inlnsf.cpp` | **A** | none | - | - | - | 2 | 2 | 1 | byte-diff:mapper31 |
| ines | 32 | `Mapper32_Init` | `32.cpp` | **B** | none | - | - | - | 6 | 3 | 0 | byte-diff:mapper32, bin:mapper32 |
| ines | 33 | `Mapper33_Init` | `33.cpp` | **A** | hblank | - | - | - | 3 | 2 | 0 | byte-diff:mapper33, bin:mapper33 |
| ines | 34 | `Mapper34_Init` | `34.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper34, bin:mapper34 |
| ines | 35 | `UNLSC127_Init` | `sc-127.cpp` | **B** | hblank | - | - | - | 4 | 3 | 0 | byte-diff:mapper35 |
| ines | 36 | `Mapper36_Init` | `36.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper36, bin:mapper36 |
| ines | 40 | `Mapper40_Init` | `40.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper40, bin:mapper40 |
| ines | 41 | `Mapper41_Init` | `41.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper41, bin:mapper41 |
| ines | 42 | `Mapper42_Init` | `42.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper42, bin:mapper42 |
| ines | 43 | `Mapper43_Init` | `43.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper43, bin:mapper43 |
| ines | 46 | `Mapper46_Init` | `46.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper46, bin:mapper46 |
| ines | 48 | `Mapper48_Init` | `33.cpp` | **A** | hblank | - | - | - | 3 | 2 | 0 | byte-diff:mapper48, bin:mapper48 |
| ines | 50 | `Mapper50_Init` | `50.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper50, bin:mapper50 |
| ines | 51 | `Mapper51_Init` | `51.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper51, bin:mapper51 |
| ines | 53 | `Supervision16_Init` | `supervision.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper53, bin:mapper53 |
| ines | 57 | `Mapper57_Init` | `57.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper57, bin:mapper57 |
| ines | 62 | `Mapper62_Init` | `62.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper62, bin:mapper62 |
| ines | 64 | `Mapper64_Init` | `tengen.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper64, bin:mapper64 |
| ines | 65 | `Mapper65_Init` | `65.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper65, bin:mapper65 |
| ines | 67 | `Mapper67_Init` | `67.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper67, bin:mapper67 |
| ines | 68 | `Mapper68_Init` | `68.cpp` | **B** | none | - | - | - | 9 | 3 | 0 | byte-diff:mapper68, bin:mapper68 |
| ines | 69 | `Mapper69_Init` | `69.cpp` | **C** | cpu-tick | pure | NSF | - | 7 | 3 | 0 | byte-diff:mapper69, bin:mapper69 |
| ines | 71 | `Mapper71_Init` | `71.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper71, bin:mapper71 |
| ines | 72 | `Mapper72_Init` | `72.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper72, bin:mapper72 |
| ines | 73 | `Mapper73_Init` | `vrc3.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 0 | byte-diff:mapper73, bin:mapper73 |
| ines | 75 | `Mapper75_Init` | `vrc1.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper75, bin:mapper75 |
| ines | 77 | `Mapper77_Init` | `77.cpp` | **A** | none | - | - | - | 2 | 3 | 0 | byte-diff:mapper77, bin:mapper77 |
| ines | 79 | `Mapper79_Init` | `79.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper79, bin:mapper79 |
| ines | 80 | `Mapper80_Init` | `80.cpp` | **C** | none | - | - | - | 5 | 2 | 0 | byte-diff:mapper80, bin:mapper80 |
| ines | 82 | `Mapper82_Init` | `82.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper82, bin:mapper82 |
| ines | 83 | `Mapper83_Init` | `yoko.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 0 | byte-diff:mapper83, bin:mapper83 |
| ines | 85 | `Mapper85_Init` | `vrc7.cpp` | **C** | cpu-tick | pure | VRC7 | - | 3 | 3 | 0 | byte-diff:vrc7, bin:vrc7 |
| ines | 88 | `Mapper88_Init` | `88.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper88, bin:mapper88 |
| ines | 90 | `Mapper90_Init` | `90.cpp` | **C** | cpu-tick | pure | - | - | 10 | 2 | 0 | byte-diff:mapper90, bin:mapper90 |
| ines | 91 | `Mapper91_Init` | `91.cpp` | **A** | hblank | - | - | - | 3 | 2 | 0 | byte-diff:mapper91, bin:mapper91 |
| ines | 95 | `Mapper95_Init` | `80.cpp` | **C** | none | - | - | - | 5 | 2 | 0 | byte-diff:mapper95, bin:mapper95 |
| ines | 96 | `Mapper96_Init` | `96.cpp` | **C** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper96, bin:mapper96 |
| ines | 99 | `Mapper99_Init` | `99.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper99, bin:mapper99 |
| ines | 103 | `Mapper103_Init` | `103.cpp` | **A** | none | - | - | - | 6 | 3 | 0 | byte-diff:mapper103, bin:mapper103 |
| ines | 105 | `Mapper105_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mapper105, bin:mapper105, savestate, wav:mmc1 |
| ines | 106 | `Mapper106_Init` | `106.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 0 | byte-diff:mapper106, bin:mapper106 |
| ines | 108 | `Mapper108_Init` | `108.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper108, bin:mapper108 |
| ines | 111 | `Mapper111_Init` | `cheapocabra.cpp` | **C** | none | - | - | flash | 4 | 4 | 0 | byte-diff:mapper111, bin:mapper111 |
| ines | 112 | `Mapper112_Init` | `112.cpp` | **B** | none | - | - | - | 3 | 3 | 2 | byte-diff:mapper112, bin:mapper112 |
| ines | 116 | `UNLSL12_Init` | `116.cpp` | **A** | hblank | - | - | - | 3 | 2 | 0 | byte-diff:mapper116, bin:mapper116 |
| ines | 117 | `Mapper117_Init` | `117.cpp` | **A** | hblank | - | - | - | 2 | 2 | 0 | byte-diff:mapper117, bin:mapper117 |
| ines | 120 | `Mapper120_Init` | `120.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper120, bin:mapper120 |
| ines | 125 | `LH32_Init` | `lh32.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper125, bin:mapper125 |
| ines | 132 | `UNL22211_Init` | `01-222.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | byte-diff:mapper132, bin:mapper132 |
| ines | 133 | `SA72008_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper133, bin:mapper133 |
| ines | 136 | `TCU02_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper136, bin:mapper136 |
| ines | 137 | `S8259D_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper137, bin:mapper137 |
| ines | 138 | `S8259B_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper138, bin:mapper138 |
| ines | 139 | `S8259C_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper139, bin:mapper139 |
| ines | 141 | `S8259A_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper141, bin:mapper141 |
| ines | 142 | `UNLKS7032_Init` | `ks7032.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:mapper142, bin:mapper142 |
| ines | 143 | `TCA01_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper143, bin:mapper143 |
| ines | 145 | `SA72007_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper145, bin:mapper145 |
| ines | 146 | `SA0161M_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper146, bin:mapper146 |
| ines | 147 | `TCU01_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper147, bin:mapper147 |
| ines | 148 | `SA0037_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper148, bin:mapper148 |
| ines | 149 | `SA0036_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper149, bin:mapper149 |
| ines | 150 | `S74LS374N_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper150, bin:mapper150 |
| ines | 151 | `Mapper151_Init` | `151.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper151, bin:mapper151 |
| ines | 153 | `Mapper153_Init` | `bandai.cpp` | **C** | cpu-tick | pure | - | eeprom,barcode | 6 | 6 | 1 | byte-diff:bandai, bin:bandai |
| ines | 154 | `Mapper154_Init` | `88.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 155 | `Mapper155_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| ines | 156 | `Mapper156_Init` | `156.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper156, bin:mapper156 |
| ines | 157 | `Mapper157_Init` | `bandai.cpp` | **C** | cpu-tick | pure | - | eeprom,barcode | 6 | 6 | 1 | byte-diff:bandai, bin:bandai |
| ines | 159 | `Mapper159_Init` | `bandai.cpp` | **C** | cpu-tick | pure | - | eeprom,barcode | 6 | 6 | 1 | byte-diff:bandai, bin:bandai |
| ines | 160 | `SA009_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | byte-diff:mapper160, bin:mapper160 |
| ines | 162 | `UNLFS304_Init` | `164.cpp` | **B** | hblank | - | - | - | 6 | 5 | 0 | byte-diff:mapper162, bin:mapper162 |
| ines | 163 | `Mapper163_Init` | `164.cpp` | **B** | hblank | - | - | - | 6 | 5 | 0 | byte-diff:mapper163, bin:mapper163 |
| ines | 164 | `Mapper164_Init` | `164.cpp` | **B** | hblank | - | - | - | 6 | 5 | 0 | byte-diff:mapper164, bin:mapper164 |
| ines | 166 | `Mapper166_Init` | `subor.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper166, bin:mapper166 |
| ines | 167 | `Mapper167_Init` | `subor.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper167, bin:mapper167 |
| ines | 168 | `Mapper168_Init` | `168.cpp` | **A** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper168, bin:mapper168 |
| ines | 170 | `Mapper170_Init` | `170.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper170, bin:mapper170 |
| ines | 171 | `Mapper171_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| ines | 172 | `Mapper172_Init` | `01-222.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | byte-diff:mapper172, bin:mapper172 |
| ines | 173 | `Mapper173_Init` | `01-222.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | byte-diff:mapper173, bin:mapper173 |
| ines | 175 | `Mapper175_Init` | `175.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper175, bin:mapper175 |
| ines | 177 | `Mapper177_Init` | `177.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | byte-diff:mapper177, bin:mapper177 |
| ines | 178 | `Mapper178_Init` | `178.cpp` | **C** | cpu-tick | pure | - | - | 6 | 3 | 0 | byte-diff:mapper178 |
| ines | 181 | `Mapper181_Init` | `185.cpp` | **A** | none | - | - | - | 2 | 2 | 2 | byte-diff:mapper181, bin:mapper181 |
| ines | 183 | `Mapper183_Init` | `183.cpp` | **A** | hblank | - | - | - | 2 | 2 | 0 | byte-diff:mapper183, bin:mapper183 |
| ines | 185 | `Mapper185_Init` | `185.cpp` | **A** | none | - | - | - | 2 | 2 | 2 | byte-diff:mapper185, bin:mapper185 |
| ines | 186 | `Mapper186_Init` | `186.cpp` | **B** | none | - | - | - | 6 | 3 | 1 | byte-diff:mapper186, bin:mapper186 |
| ines | 188 | `Mapper188_Init` | `karaoke.cpp` | **A** | none | - | - | - | 3 | 3 | 2 | byte-diff:mapper188, bin:mapper188 |
| ines | 190 | `Mapper190_Init` | `190.cpp` | **B** | none | - | - | - | 5 | 5 | 1 | byte-diff:mapper190, bin:mapper190 |
| ines | 193 | `Mapper193_Init` | `193.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | byte-diff:mapper193, bin:mapper193 |
| ines | 206 | `Mapper206_Init` | `206.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | byte-diff:mapper206, bin:mapper206 |
| ines | 207 | `Mapper207_Init` | `80.cpp` | **C** | none | - | - | - | 5 | 2 | 0 | **无锚** |
| ines | 209 | `Mapper209_Init` | `90.cpp` | **C** | cpu-tick | pure | - | - | 10 | 2 | 0 | **无锚** |
| ines | 210 | `Mapper210_Init` | `n106.cpp` | **C** | cpu-tick | pure | N106 | - | 8 | 5 | 0 | byte-diff:mapper210, bin:mapper210 |
| ines | 211 | `Mapper211_Init` | `90.cpp` | **C** | cpu-tick | pure | - | - | 10 | 2 | 0 | **无锚** |
| ines | 216 | `Mapper216_Init` | `bonza.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | **无锚** |
| ines | 218 | `Mapper218_Init` | `datalatch.cpp` | **C** | none | - | - | - | 1 | 2 | 1 | **无锚** |
| ines | 220 | `QTAi_Init` | `vrc5.cpp` | **C** | cpu-tick | pure | - | - | 4 | 4 | 0 | **无锚** |
| ines | 221 | `UNLN625092_Init` | `n625092.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| ines | 222 | `Mapper222_Init` | `222.cpp` | **A** | hblank | - | - | - | 2 | 2 | 1 | **无锚** |
| ines | 225 | `Mapper225_Init` | `225.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | **无锚** |
| ines | 226 | `Mapper226_Init` | `bmc42in1r.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 228 | `Mapper228_Init` | `228.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | **无锚** |
| ines | 230 | `Mapper230_Init` | `230.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 232 | `Mapper232_Init` | `232.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| ines | 233 | `Mapper233_Init` | `bmc42in1r.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 234 | `Mapper234_Init` | `234.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| ines | 235 | `Mapper235_Init` | `235.cpp` | **A** | none | - | - | - | 2 | 2 | 1 | **无锚** |
| ines | 243 | `S74LS374NA_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| ines | 244 | `Mapper244_Init` | `244.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 246 | `Mapper246_Init` | `246.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | **无锚** |
| ines | 252 | `Mapper252_Init` | `252.cpp` | **C** | cpu-tick | pure | - | - | 3 | 4 | 0 | **无锚** |
| ines | 253 | `Mapper253_Init` | `253.cpp` | **C** | cpu-tick | pure | - | - | 3 | 4 | 0 | **无锚** |
| ines | 255 | `Mapper255_Init` | `225.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | **无锚** |
| ines | 256 | `UNLOneBus_Init` | `onebus.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 1 | **无锚** |
| ines | 257 | `UNLPEC586Init` | `pec-586.cpp` | **B** | none | - | - | - | 5 | 3 | 0 | **无锚** |
| ines | 342 | `COOLGIRL_Init` | `coolgirl.cpp` | **C** | cpu-tick | pure | - | flash,cfi | 3 | 4 | 0 | **无锚** |
| ines | 354 | `Mapper354_Init` | `354.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| ines | 470 | `INX_007T_Init` | `inx007t.cpp` | **C** | none | - | - | - | 3 | 4 | 0 | **无锚** |
| ines | 471 | `Mapper471_Init` | `471.cpp` | **A** | hblank | - | - | - | 2 | 3 | 0 | **无锚** |
| ines | 547 | `QTAi_Init` | `vrc5.cpp` | **C** | cpu-tick | pure | - | - | 4 | 4 | 0 | **无锚** |
| unif | 12-IN-1 | `BMC12IN1_Init` | `12in1.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | 13in1JY110 | `BMC13in1JY110_Init` | `bmc13in1jy110.cpp` | **A** | none | - | - | - | 2 | 2 | 2 | **无锚** |
| unif | 22211 | `UNL22211_Init` | `01-222.cpp` | **A** | none | - | - | - | 4 | 2 | 0 | **无锚** |
| unif | 3D-BLOCK | `UNL3DBlock_Init` | `3d-block.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | **无锚** |
| unif | 42in1ResetSwitch | `Mapper226_Init` | `bmc42in1r.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | 64in1NoRepeat | `BMC64in1nr_Init` | `bmc64in1nr.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | 70in1 | `BMC70in1_Init` | `bmc70in1.cpp` | **A** | none | - | - | - | 2 | 2 | 1 | **无锚** |
| unif | 70in1B | `BMC70in1B_Init` | `bmc70in1.cpp` | **A** | none | - | - | - | 2 | 2 | 1 | **无锚** |
| unif | 8157 | `UNL8157_Init` | `8157.cpp` | **A** | none | - | - | - | 2 | 2 | 1 | **无锚** |
| unif | AC08 | `AC08_Init` | `ac-08.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | AX5705 | `UNLAX5705_Init` | `ax5705.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | BB | `UNLBB_Init` | `bb.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | BS-5 | `BMCBS5_Init` | `bs-5.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | CC-21 | `UNLCC21_Init` | `mihunche.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | CITYFIGHT | `UNLCITYFIGHT_Init` | `cityfighter.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | **无锚** |
| unif | DANCE | `UNLOneBus_Init` | `onebus.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 1 | **无锚** |
| unif | DANCE2000 | `UNLD2000_Init` | `dance2000.cpp` | **C** | none | - | - | - | 4 | 3 | 0 | **无锚** |
| unif | DREAMTECH01 | `DreamTech01_Init` | `dream.cpp` | **A** | none | - | - | - | 2 | 3 | 1 | **无锚** |
| unif | EDU2000 | `UNLEDU2000_Init` | `edu2000.cpp` | **B** | none | - | - | - | 3 | 3 | 1 | **无锚** |
| unif | EKROM | `EKROM_Init` | `mmc5.cpp` | **C** | none | - | MMC5 | - | 7 | 8 | 0 | byte-diff:mmc5, bin:mmc5, savestate |
| unif | ELROM | `ELROM_Init` | `mmc5.cpp` | **C** | none | - | MMC5 | - | 7 | 8 | 0 | byte-diff:mmc5, bin:mmc5, savestate |
| unif | ETROM | `ETROM_Init` | `mmc5.cpp` | **C** | none | - | MMC5 | - | 7 | 8 | 0 | byte-diff:mmc5, bin:mmc5, savestate |
| unif | EWROM | `EWROM_Init` | `mmc5.cpp` | **C** | none | - | MMC5 | - | 7 | 8 | 0 | byte-diff:mmc5, bin:mmc5, savestate |
| unif | FS304 | `UNLFS304_Init` | `164.cpp` | **B** | hblank | - | - | - | 6 | 5 | 0 | **无锚** |
| unif | GS-2004 | `BMCGS2004_Init` | `gs-2004.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | GS-2013 | `BMCGS2013_Init` | `gs-2013.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | Ghostbusters63in1 | `BMCGhostbusters63in1_Init` | `ghostbusters63in1.cpp` | **A** | none | - | - | - | 2 | 3 | 0 | **无锚** |
| unif | KONAMI-QTAI | `QTAi_Init` | `vrc5.cpp` | **C** | cpu-tick | pure | - | - | 4 | 4 | 0 | **无锚** |
| unif | KS7010 | `UNLKS7010_Init` | `ks7010.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | KS7012 | `UNLKS7012_Init` | `ks7012.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | **无锚** |
| unif | KS7013B | `UNLKS7013B_Init` | `ks7013.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | KS7016 | `UNLKS7016_Init` | `ks7016.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | KS7017 | `UNLKS7017_Init` | `ks7017.cpp` | **C** | cpu-tick | pure | - | - | 4 | 3 | 2 | **无锚** |
| unif | KS7030 | `UNLKS7030_Init` | `ks7030.cpp` | **A** | none | - | - | - | 7 | 3 | 0 | **无锚** |
| unif | KS7031 | `UNLKS7031_Init` | `ks7031.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | KS7032 | `UNLKS7032_Init` | `ks7032.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | **无锚** |
| unif | KS7037 | `UNLKS7037_Init` | `ks7037.cpp` | **B** | none | - | - | - | 3 | 4 | 0 | **无锚** |
| unif | KS7057 | `UNLKS7057_Init` | `ks7057.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | LE05 | `LE05_Init` | `le05.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | LH10 | `LH10_Init` | `ks7037.cpp` | **B** | none | - | - | - | 3 | 4 | 0 | **无锚** |
| unif | LH32 | `LH32_Init` | `lh32.cpp` | **B** | none | - | - | - | 3 | 3 | 0 | **无锚** |
| unif | LH53 | `LH53_Init` | `lh53.cpp` | **C** | cpu-tick | pure | - | - | 4 | 3 | 0 | **无锚** |
| unif | MARIO1-MALEE2 | `MALEE_Init` | `malee.cpp` | **A** | none | - | - | - | 2 | 3 | 4 | **无锚** |
| unif | N625092 | `UNLN625092_Init` | `n625092.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | NTBROM | `Mapper68_Init` | `68.cpp` | **B** | none | - | - | - | 9 | 3 | 0 | **无锚** |
| unif | NovelDiamond9999999in1 | `Novel_Init` | `novel.cpp` | **A** | none | - | - | - | 2 | 3 | 2 | **无锚** |
| unif | OneBus | `UNLOneBus_Init` | `onebus.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 1 | **无锚** |
| unif | PEC-586 | `UNLPEC586Init` | `pec-586.cpp` | **B** | none | - | - | - | 5 | 3 | 0 | **无锚** |
| unif | SA-002 | `TCU02_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-0036 | `SA0036_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-0037 | `SA0037_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-009 | `SA009_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-016-1M | `SA0161M_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-72007 | `SA72007_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-72008 | `SA72008_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SA-NROM | `TCA01_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | SAROM | `SAROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SBROM | `SBROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SC-127 | `UNLSC127_Init` | `sc-127.cpp` | **B** | hblank | - | - | - | 4 | 3 | 0 | **无锚** |
| unif | SCROM | `SCROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SEROM | `SEROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SGROM | `SGROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SKROM | `SKROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SL12 | `UNLSL12_Init` | `116.cpp` | **A** | hblank | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | SL1ROM | `SL1ROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SLROM | `SLROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SMB2J | `UNLSMB2J_Init` | `09-034a.cpp` | **C** | cpu-tick | pure | - | - | 4 | 2 | 0 | **无锚** |
| unif | SNROM | `SNROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SOROM | `SOROM_Init` | `mmc1.cpp` | **C** | cpu-tick | pure | - | - | 4 | 8 | 2 | byte-diff:mmc1, bin:mmc1, savestate, wav:mmc1 |
| unif | SSS-NROM-256 | `SSSNROM_Init` | `famicombox.cpp` | **B** | hblank | - | - | - | 4 | 3 | 0 | **无锚** |
| unif | Sachen-74LS374N | `S74LS374N_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Sachen-74LS374NA | `S74LS374NA_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Sachen-8259A | `S8259A_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Sachen-8259B | `S8259B_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Sachen-8259C | `S8259C_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Sachen-8259D | `S8259D_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | Supervision16in1 | `Supervision16_Init` | `supervision.cpp` | **A** | none | - | - | - | 3 | 2 | 0 | **无锚** |
| unif | T-230 | `UNLT230_Init` | `vrc2and4.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 1 | byte-diff:vrc2and4, bin:vrc2and4, savestate |
| unif | T-262 | `BMCT262_Init` | `t-262.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | TC-U01-1.5M | `TCU01_Init` | `sachen.cpp` | **B** | none | - | - | - | 11 | 23 | 4 | **无锚** |
| unif | TEK90 | `Mapper90_Init` | `90.cpp` | **C** | cpu-tick | pure | - | - | 10 | 2 | 0 | **无锚** |
| unif | TF1201 | `UNLTF1201_Init` | `tf-1201.cpp` | **A** | hblank | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | Transformer | `Transformer_Init` | `transformer.cpp` | **C** | cpu-tick | pure | - | - | 3 | 3 | 4 | **无锚** |
| unif | UNROM-512-8 | `UNROM512_Init` | `unrom512.cpp` | **C** | none | - | - | flash,cfi | 3 | 10 | 0 | **无锚** |
| unif | UNROM-512-16 | `UNROM512_Init` | `unrom512.cpp` | **C** | none | - | - | flash,cfi | 3 | 10 | 0 | **无锚** |
| unif | UNROM-512-32 | `UNROM512_Init` | `unrom512.cpp` | **C** | none | - | - | flash,cfi | 3 | 10 | 0 | **无锚** |
| unif | VRC7 | `UNLVRC7_Init` | `vrc7p.cpp` | **C** | cpu-tick | pure | - | - | 2 | 2 | 0 | byte-diff:vrc7, bin:vrc7 |
| unif | YOKO | `UNLYOKO_Init` | `yoko.cpp` | **C** | cpu-tick | pure | - | - | 7 | 3 | 0 | **无锚** |
| unif | SB-2000 | `UNLSB2000_Init` | `sb-2000.cpp` | **A** | none | - | - | - | 4 | 3 | 0 | **无锚** |
| unif | EH8813A | `UNLEH8813A_Init` | `eh8813a.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | HP898F | `BMCHP898F_Init` | `hp898f.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | RT-01 | `UNLRT01_Init` | `rt-01.cpp` | **A** | none | - | - | - | 1 | 2 | 6 | **无锚** |
| unif | 80013-B | `BMC80013B_Init` | `80013-B.cpp` | **A** | none | - | - | - | 2 | 2 | 0 | **无锚** |
| unif | FNS | `FNS_Init` | `fns.cpp` | **C** | cpu-tick | pure | - | - | 7 | 7 | 0 | **无锚** |
| unif | COOLGIRL | `COOLGIRL_Init` | `coolgirl.cpp` | **C** | cpu-tick | pure | - | flash,cfi | 3 | 4 | 0 | **无锚** |
