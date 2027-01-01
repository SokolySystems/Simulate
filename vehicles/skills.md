---
name: vehicle-engineering-and-modeling
description: >-
  Reusable model-based pipeline for adding or refining a historically accurate
  vehicle in the Simulate workspace: batch/serial lock and source verification
  with per-value provenance, package naming and layout, drawing digitisation and
  drawing-frame geometry, JSBSim flight model calibrated sourced-physics-first
  (powerplant, measured and BEM propeller maps, governors, mass), air-data,
  instrument packs and cockpit, closed-loop test flying against the source test
  card with a validation record, per-vehicle camera views, and photo alignment
  by camera resection for exterior and cockpit. Routes to photo registration,
  MBD signals and faults, or mechanical inspection and render tiers. Worked examples: vehicles/p38g,
  vehicles/c172s, vehicles/c172p, vehicles/apollo-11, vehicles/hst.
---

# `vehicles/` 載具工程考證與模型化流水線 (`skills.md`)

本文件是新增或精修 `Simulate` 載具的標準流水線，以 [`vehicles/p38g`](p38g/Cargo.toml)（Lockheed P-38G-13-LO）為完整範例，[`vehicles/c172s`](c172s/syspack.json)（N642SP，172S8050）與 [`vehicles/c172p`](c172p/syspack.json)（D-ECJB，Reims F172P）為單發輕型機子型號與尾號塗裝分離範例，[`vehicles/apollo-11`](apollo-11/Cargo.toml) 與 [`vehicles/hst`](hst/Cargo.toml)（後 SM4 哈伯太空望遠鏡）為非飛機／太空載具與複雜軌道裝配範例。依任務範圍選擇階段，檢查其實際依賴；**純模型精修可在 1、2、3、7 間迭代，不以完成 FDM、座艙或試飛為前提**。外形、機械動畫準備與飛行性能各自驗收，不以其中一項通過代替另一項。

| 階段 | 產出物 | 驗收門檻 |
|---|---|---|
| 1 原始資料考證 | 數值附來源位置、單位、基準與構型；性能數據另附工作條件及限制 | 無來源的數字不得進入 FDM 或試飛卡；轉錄表逐頁核對 |
| 2 命名與包結構 | `vehicles/<id>/` 目錄、crate、`syspack.json` | `cargo check`、`syspack_rehash.py`、builtin 載入測試 |
| 3 幾何 | 數位化圖紙、網格、`geometry/landmarks.json` | 匯出網格的輪廓、剖面、尺寸與結構基準；涉及 FDM 時再核對接地點 |
| 4 飛行動力學 | `fdm/<id>.xml`、設計輸入 `design/*.json` | 引擎探針、螺旋槳表可由設計檔重生 |
| 5 大氣資料、儀表與座艙 | 皮托靜壓裝置、PEC、儀表包引用、座艙契約 | PEC 載入與指示空速測試 |
| 6 閉環試飛 | `performance/poh_benchmarks.json`、`performance/validation.json` | 試飛卡逐列結果與驗證紀錄一致 |
| 7 視覺 | 表面、`views/cameras.json`、照片對齊 | 對齊視角下逐張目視、重投影殘差測試 |

## 按任務選讀

保留本頁的構型、來源與交接規則。只載入有關的工作指引。階段說明工作次序，下面的分工說明誰擁有資料和哪些證據足夠。

| 任務 | 專項技能 | 交付依據 |
| --- | --- | --- |
| 外形、內裝、材質與相機 | [幾何與照片](skills/vehicle-photo-fit/SKILL.md) | 圖紙尺寸、同機位疊圖、保留視角和誤差 |
| MBD、匯流排、襟翼、配平、指示或故障 | [系統與回授](skills/vehicle-systems/SKILL.md) | 命令、實際輸出、讀值分離的台架與整機測試 |
| 鋼索、齒輪、裝配、檢修與飛行端可見性 | [檢修與可見層](skills/vehicle-inspection/SKILL.md) | 獨立零件、動態間隙、顯示成本、發行包隔離 |

跨層改動沿同一個部件核對。例如襟翼改動從馬達供電與限位追到螺桿、兩翼與機械指針，再以實際顯示機位核對。只改塗裝時沿用原有運算模型。交接時逐項列出已驗證的層級。

## 接手與逐步交付

每個可交接步驟都要能由另一個代理接續：讀取本文件、相關工具與任務範圍，完成修改後執行相應驗證並讀取結果，再交付可重現的產出。步驟結束時核對本文件與實際流程；有可重用的新知或失效指令就原位更新，沒有流程變化則保留原文。

- **確認工作對象**：辨識構型／塗裝、原始生成器、正式安裝包與候選版本。讀取現有變更及授權邊界；模型檢查、模擬器程式修改、啟動場景和外部發佈分別依任務授權，不能由本文件推定額外權限。
- **交接可執行的依據**：在任務對話、PR 或既有驗證輸出交代實際檔案路徑、必要的工具版本／依賴、工作目錄、重建與驗證命令、來源連結及頁／原圖像素座標、單位／基準／不確定性。每種交付列明適用閘門及未覆蓋項；驗證結果綁定輸入、生成器、檢查器與產出的雜湊及對應截圖，包含讀過的命令結果、退出碼、通過範圍與尚未解決的失敗。單靠「已驗證」或一張漂亮截圖不足以交接。
- **候選與正式交付分開**：未通過整體驗收的候選不得覆寫正式資產。接手時重新核對雜湊與適用範圍；獨立零件、整體裝配、各 LOD、材質、目的模擬器的動作各自給出結論。截圖、GLB、USD、生成器與測試所用二進位必須對應同一候選，不能以快取或另一個 worktree 的成功代替。
- **留下可重建的工作**：驗收後把所需生成邏輯和有效檢查納入既有工具及資產打包流程，確認交付的來源能重建結果；打包清單須包含間接匯入的模組及必要資產，暫存目錄不可成為正式交付的唯一依賴。本文件保存穩定方法與使用方式，任務進度、日期、臨時路徑和當次測試數不追加成文件日誌。交接要明示未完成項及下一個可執行檢查，不把未驗證範圍改稱完成。

---

## 1. 原始資料考證 (Stage 1)

先鎖定**具體批次／子型號或序號**（P-38G-13-LO 而非泛稱 P-38；G 型無俯衝恢復襟翼、無液壓副翼助力、機翼前緣中冷器），不同批次的動力、氣動與系統不得混用。

### 1.1 文獻優先順序
1. **官方飛行試驗報告**（含實測條件，權重最高）：如 AAF Materiel Center Memorandum Report FS-M-19-1538-A（P-38G-1 42-12687：各高度平飛速度、爬升率、進氣壓力、每發 BHP 與限制因素）、FS-M-19-1492-A（42-12690：失速速度、皮托靜壓頭位置與位置誤差表）。掃描 PDF 需逐頁讀圖。
2. **飛行操作手冊 / T.O. / POH**（限制速度、程序、性能表）。
3. **製造商規格書**（保證性能、設計重量）與**工程圖**（總體佈置、站位）。區分有圖號、適用構型及尺寸標註的製造／維修圖，與供模型製作用的三視圖、作者重繪及套件說明書；後者可作外形參考，不能宣稱製造公差精度。
4. **NACA 報告**（翼型、螺旋槳實測、可壓縮性）。
5. **遊戲或模擬器社群資料**：未附原始出處的參數只能作交叉提示，不得直接作 FDM 數值來源。依原始文件的作者、用途與可核驗性分類，不依託管網站分類；社群網站收錄的作者圖紙仍可作帶不確定性的模型外形參考。

### 1.2 數據的適用條件
幾何量測記錄單位、基準、構型／單機、來源位置與不確定性。性能數據另需重量、重心、構型（襟翼／起落架／冷卻風門）、高度、功率設定（進氣壓力 inHg + rpm，而非「全油門」）、混合比及**限制因素**；純外形量測不要求無關的發動機工作點。例：42-12687 在 22,600 ft 以 44.7 inHg 達 404 mph，該高度即渦輪臨界高度；24,400 ft 起受化油器進氣溫度限制；30,000 ft 起受渦輪轉速限制。限制因素直接決定增壓模型（§4.2）。

### 1.3 IAS / 水柱空速 / CAS 的拆分
試驗報告的空速常分四欄：指示空速、水柱空速（扣除儀表誤差）、校正空速、裝機誤差。**儀表誤差屬於儀表（進儀表包），位置誤差屬於機體靜壓孔（進 PEC）**。42-12690：IAS 115 → 水柱 113 → CAS 127 mph，即儀表誤差 +2、位置誤差 −14 mph。

### 1.4 座標系
| 座標系 | +X | +Y | +Z | 單位 | 用途 |
|---|---|---|---|---|---|
| 工廠站位 `FS`/`BL`/`WL` | `FS` 向後 | `BL` 向右 | `WL` 向上 | in | 工程圖、隔框表、JSBSim 結構框架（§3） |
| 建模 / OpenUSD | 右 | 前 | 上 | m | `vehicles/<id>` 網格與 `.usda` |
| `syspack.json` 機體、`views/cameras.json` | 前 | 右 | 下 | m | 質量、裝置掛載點、相機位置 |

### 1.5 來源核對
- **手冊適用性**：以序號查手冊版本與適用序號段（N642SP = 172S8050 → 172S Information Manual Rev 5，172S8001 起）；不同序號段的手冊不得混用。該機與手冊構型的差異（如未裝輪罩）寫成 FDM 屬性，由試飛卡的 `handbook_configuration` 只在手冊點套用。
- **逐值出處、逐頁核對**：轉錄的表格每個數值附「圖號、頁、欄」，提交前逐頁對照原圖。
- **讀項目名稱，不只讀數字**：設備清單同一列的力臂可能屬於煞車總成而非輪軸；工程圖上的「ground line (static)」與槳弧高度也不是停放姿態或機高。
- **證據衝突**：先核對機號、日期、改裝、受載姿態、圖紙適用性與掃描／鏡頭畸變。尺寸依可靠標註，外觀用多角度同構型照片交叉檢查；不能一律讓照片或圖紙勝出。尚不能解開的衝突保留來源與不確定性，不以美觀推論替代實物證據。
- **生成圖與其他模型**：AI 圖像、重建模型與套件示意可提示待查特徵，不能作為獨立尺寸、剖面或機構證據。外部流程先核對程式、授權、依賴、服務成本及真正輸出；可採用可重現的建模方法，但其展示、數字或成功訊息仍須由適用的原始資料與本專案檢查獨立驗證。
- **實飛紀錄的可採性**：只有日期、風（RAP/HRRR 再分析沿航跡取樣）、轉速（可由錄影音軌的槳葉通過頻率讀出：二葉槳 rpm = 30 × Hz）與機號都確定時才進 `empirical_segments` 評分；否則移到 `excluded_empirical_segments` 並以 `excluded_because` 寫明原因與證據。

---

## 2. 命名與包結構 (Stage 2)

### 2.1 命名、子型號家族與外部塗裝／變體包匯入
- 目錄、套件 id、crate 名一律用**小寫機型代號＋子型號**：`vehicles/p38g`、`"id": "p38g"`、`sim-p38g`、`fdm/p38g.xml`。只有子型號造成動力、氣動或系統差異時才帶子型號（如 `vehicles/c172s` 為 180 BHP IO-360-L2A + 76×60 槳、2,550 lb MTOW；`vehicles/c172p` 為 160 BHP O-320-D2J + 75×57 槳、2,400 lb MTOW）。
- **機型家族（Variant Family）**：`sim_pack::VariantRegistry` 將同系子型號歸入同一 `family`（如 `family: "c172"` 下掛 `c172s` 與 `c172p`，並保留舊連結相容別名 `"c172"` → `"c172s"`）。每個子型號各自擁有 `Liveries/catalog.json`（`default_livery` 指派預設尾號：`c172s` 為 `"n642sp"`，`c172p` 為 `"d-ecjb"`）。
- **單一機身（序號、註冊號、部隊、機名）是塗裝或個別機 OpenUSD 覆蓋層，不是載具**：共用乾淨白模基礎舞台 `usd/c172s_airframe.usda` / `usd/c172p_airframe.usda`，每架機在 `usd/<tail>_livery.usda` 與 `usd/<tail>.usda` 以 `subLayers` 覆寫底色、投影條紋網格、註冊號字元與垂尾國籍章（由 `vehicles/tools/c172_livery.py` 從 `usd/<tail>_livery.json` 重生），不複製基礎網格、不寫進 crate 名稱。
- **外部塗裝與變體包動態匯入**：`sim_pack::LiverySpec`（宣告式 JSON：註冊號規範、底漆、條紋軌跡、垂尾色帶）與 `ExternalLiveryBundle` 支援在原生與 `wasm32` 執行期匯入外部塗裝（含可選 `.usda` 覆蓋層，或由 `sim_maplibre::usd_aircraft::compose_livery_stage` 即時射線投影到基礎機身網格），原生端亦支援透過 `VariantRegistry::import_variant_dir`、`SIMULATE_IMPORT_LIVERY` 與 `SIMULATE_IMPORT_VARIANT` 載入外部 `syspack.json` 變體目錄與塗裝。
- 改名時同步：目錄、crate 名、workspace member 與依賴別名、`syspack.json` 的 `id`/`name`、JSBSim `fdm_config name` 與 `dynamics.JsbsimXml`、塗裝目錄的 `aircraft_id`/`dlc_mount_point`、`sim-pack/src/builtin.rs` 的 `include_bytes!` 路徑、`simulate-app`/`sim-maplibre` 的符號。最後 `grep` 舊字串歸零並 `cargo check` 下游 crate。

### 2.2 依賴規則
載具 crate **不得依賴** `sim-maplibre`、`sim-render`、`wgpu` 或視窗系統；渲染適配層只消費載具 crate 產出的網格與動畫狀態。可依賴數學、序列化、`openusd`、`mbd-core`、`sim-core`、`sim-pack`、`sim-geo`、`sim-atmosphere`。提交前自行檢查 `Cargo.toml`。

### 2.3 目錄
```text
vehicles/<id>/
├── Cargo.toml / src/          # 幾何 crate（如有）
├── syspack.json               # 信任根：每個資產的 sha256 與大小
├── fdm/<id>.xml               # JSBSim 模型
├── design/*.json              # 數位化工程圖、螺旋槳規格（含 provenance）
├── geometry/landmarks.json    # 結構基準（§3）
├── performance/
│   ├── poh_benchmarks.json        # 試飛卡（§6）
│   ├── validation.json            # 通過與未通過的列（§4.5）
│   ├── airspeed_envelope.json     # V 速度（PFD/HUD 標記）
│   └── pitot_static_calibration.json  # 位置誤差（§5.2）
├── views/cameras.json         # 預設視角（§7.2）
└── Liveries/catalog.json + Models/Liveries/*.xml
vehicles/tools/
├── propeller_bem.py           # BEM 表格與調速器反演表
├── propeller_measured.py      # 實測表＋槳尖馬赫＋BEM 的拼接表
├── propeller_check.py         # 工具對 TR 640 的檢查、表格可重生檢查
├── part_jsbsim.py             # 由零件的 engine.json / propeller.json 生成 JSBSim 片段與 ace-rs 目錄條目
└── syspack_rehash.py          # 修改資產後刷新 sha256/size 與字體、儀表包、零件的 pin
parts/
├── engines/<id>/              # kind: Engine：engine.json（逐值出處）＋ jsbsim/engine.xml、jsbsim/system-<n>.xml、ace/catalog-entry.json
└── propellers/<id>/           # kind: Propeller：propeller.json ＋ jsbsim/propeller.xml、jsbsim/system-<n>.xml、ace/catalog-entry.json
```
- `syspack.json` 為 fail-closed：**任何資產修改後必須執行** `python3 vehicles/tools/syspack_rehash.py vehicles/<id>`。新增資產先在 `assets` 加條目再 rehash；builtin 載具同步在 `sim-pack/src/builtin.rs` 以 `include_bytes!` 掛上。
- **可重用零件**（發動機、螺旋槳）是獨立的靜態 syspack（`kind: Engine` / `Propeller`、`dynamics: None`，文件資產 `engine.json` / `propeller.json`）；載具以頂層 `parts` 的 `{role, id, version, manifest_sha256}` 釘住，同一 `role` 不得重複。同型發動機或螺旋槳被多機使用時抽成零件，不複製數值。
- `./scripts/check-structure.sh`：禁止 `mod.rs`/`utils.rs`/`helpers.rs`/`common.rs`；每檔 ≤ 500 行、`lib.rs` ≤ 100 行並以 `//!` 開頭、每函式 ≤ 80 行；非測試碼不得 `+= 1`。

### 2.4 可重用零件（發動機、螺旋槳）
- 發動機與螺旋槳是獨立、有版本、以 sha256 釘住的零件包（與儀表包同形）。載具 manifest 以 `parts: [{role, id, version, manifest_sha256}]` 釘住，`role` 為 `engine0`、`propeller1` 等；`sim-pack` 依 role 將零件的 JSBSim 文件放在 `engine/<role>.xml`（`<engine file="engine0">`、`<thruster file="propeller0">`）與 `systems/<role>.xml`（`<system file="engine0"/>`）。JSBSim 系統無法參數化 `propulsion/engine[n]`，故零件為每個發動機位置各帶一份 `jsbsim/system-<n>.xml`，由 role 結尾的數字選用；發動機系統須排在螺旋槳系統之前（調速器讀取發動機系統公佈的 `available-power-hp`）。修改 `engine.json`/`propeller.json` 後依序執行 `part_jsbsim.py`、零件的 rehash，再 rehash 釘住它的載具。
- 同一機體的不同動力構型是**變體**，不是複製的 FDM：機體目錄只有一份 `fdm/<id>.xml`（以 `file=` 引用零件），預設變體為 `syspack.json`，其他變體為 `variants/<v>.json`（`DirectoryPackageSource::with_manifest`；`syspack_rehash.py` 連同變體 manifest 一起重算）。各變體只宣告自己用到的共用資產，並各帶 `performance/<v>/poh_benchmarks.json` 試飛卡（宣告兩張卡即拒絕載入）。範例：`vehicles/g4m1`（火星 11 型為校準基準，火星 15 型為同機體換發動機零件）；單一機身預設掛哪個變體記在 `design/airframes.json`，可隨證據修改。

---

## 3. 幾何 (Stage 3)

1. **數位化圖紙**：掃描不入庫。去掉尺寸線、延伸線、中心線後描出外形環，以明確單位存入 `design/<drawing>.json`（範例 `vehicles/p38g/design/an01-75f-2_general_arrangement.json` 使用英寸）。由尺寸標註的延伸線校正比例與已證實的掃描非等向變形，以畫出的基準線（FRL）註冊，不用機首尖；不能為讓模型吻合而任意拉伸圖紙。每個標註存數值與像素出處；比線條還細的部位標記解析度限制，不計入無法可靠量測的指標。掃描像素階梯不等於製造折角；可在已記錄的不確定帶內擬合平順曲線，但須對實際匯出邊界回量原圖，並重測相鄰蒙皮與內壁的交接。每個視圖明示觀察方向及畫面右／上軸，將實際匯出輪廓經同一相機投影後比對；前視圖的畫面橫軸不可直接當作機體橫軸。左右鏡像與不同站位各自重測，不能用一個發動機位置的描線驗收其他位置。
2. **剖面與放樣**：追蹤各站位的寬、高、最寬處高度、肩部、下頦與曲率轉折，不能只以圓／橢圓加長寬比代替非橢圓剖面。以圖示基準線與有依據的比例（含經證實的非等向校正）量測剖面寬高比；不能以寬、高分別縮放後的歸一化輪廓吻合驗收外形。先區分蒙皮輪廓與含整流罩、導管等附件的組合包絡；遮擋或未繪出的區域保留不確定性，不由組合包絡推定蒙皮。插值應保留有來源的站位，區分描圖／量測剖面與僅供投影或估計的導引站；不能把後者當作額外實測約束。用斜視、頂視及中性反射材質檢查站間凹陷、鼓包與曲率轉折，不能只在剖面站驗收。風擋逐片核對角點、傾角、寬高、窗框交點及實物的平板／曲面形態；平板玻璃另核對表面平面度、依來源確定的直線或曲線邊界、窗框內外邊與蒙皮貼合；以正、側、頂與斜視共同確認玻璃數量和連通關係，不能只憑單一投影補窗或窗柱。開口後不得仍留不透明蒙皮擋住玻璃，浮起的框條不能代替真正的接合面。機翼的平面形、翼型、厚度、扭轉、上反角與翼根整流分別取證；P-38G 的 NACA 23016 → 4412 等資料僅適用該構型，不外推給其他機型。其 `cockpit_reservation.rs` 公開 `CockpitInteriorContract`（儀表板框、槽位、設計眼點、操縱件、座椅），外形精修須保留座艙契約。
3. **測試實際匯出物**：從組合塗裝後重新載入的 USD／GLB 及各 LOD 切出剖面、正投影輪廓，量測尺寸、槳平面、翼根、輪軸與窗角；同時驗證封閉性、幾何面朝向、自交、材質邊界與表面縫隙，不只比生成常數；共享邊須沿同一組頂點分段，平滑法線不能掩蓋折疊或重疊面。另以中性材質和反射光照分別檢查曲面與法線連續性；非等距放樣須檢查對稱點的法線，避免三角形面積與對角線偏置造成假凹凸。匯出後對完成塗裝合成的來源重測法線，不以基礎網格代替被塗裝覆寫的表面；傳遞法線時須保留其他頂點屬性與硬邊。確認烘焙圖集沒有在窄窗框等細片留下未覆蓋的暗斑。以同一描圖點建模再回量，只證明構造與匯出一致性；獨立外形驗證須使用未參與擬合的特徵、視圖或來源。報告 IoU、最大／95% 邊界偏差及逐項殘差；門檻依來源解析度與使用距離決定，不能只在當前誤差外設一條線就宣稱準確。範例測試為 `mesh_silhouettes_match_the_an01_75f_2_general_arrangement`、`built_mesh_measures_to_the_an01_75f_2_callouts`。
4. **涉及 FDM 時的基準**：JSBSim 結構座標 x = FS、y = BL、z = 高於 FRL（in）。推力器在槳平面與推力線；BOGEY 在畫出的未受載輪胎底點，彈簧係數使靜壓縮等於圖上輪胎變形；停放高度由圖紙地面線與受載重心推導。`apps/simulate-app/src/vehicles/tests/gear_datum.rs` 比對輪底對接地點、槳盤對推力器、停放高度。
5. **結構基準**：`geometry/landmarks.json` 列出有來源的站位（槳盤、輪軸、翼根前緣…，每項附 `source`）與網格特徵規則（`feature.rule`）。載入時以最小平方擬合放置模型；殘差指出哪個特徵偏了，測試設殘差上限（`the_c172_is_placed_by_its_poh_landmarks_within_bounds`）。模型不跟隨重心。
6. **細節與可動件**：維修口、鉸鏈、鎖扣、通風口、輪艙、門板、支柱、扭力臂、煞車與管路依照片及維修圖定位；不可用均勻面板格、鉚釘或想像管線填滿未知區域。起落架區分受載／伸展行程，檢查輪軸、輪胎截面、門板與收放掃掠空間。螺旋槳核對葉數、旋向、前後槳距、弦長、厚度、扭轉與除冰區；每片槳葉的變距軸、旋轉中心及基準槳角獨立於整個轉子的旋轉軸，對轉槳的停放相位不是固定機械約束。保留可動件的獨立網格與必要樞軸；舵面須從翼面切出而非覆在完整翼面上，輪艙與艙門須有實際開口。抽樣檢查中立、過渡與端點姿態的蒙皮、門緣、支柱、輪胎干涉，未知行程與收放次序明示未驗證。重新載入後核對渲染器是否實際採用樞軸、旋向與零位，防止名稱匹配誤觸其他機型的動畫；匯出 metadata 或預覽轉動不等於運行時正確。這是模型準備，不代表調速器、順槳、液壓系統或 FDM 已驗證。
7. **尺寸預算**：依預期視距、同屏數量、動畫及目標平台設定三角形、材質、貼圖與檔案大小預算。優先保留剪影、剖面、窗框和機械軸線；LOD 可刪除不能分辨的細節，不能把輪轂壓成多角塊、讓塗裝裂開或移動接地面。每次精簡後對實際匯出物重測，精細版與遊戲版分別驗收。
8. **USD package size**. Repeated saves to a USDC file can retain obsolete sample data. Before simplifying visible geometry, export the edited layer to a fresh crate. Keep the package entry names, texture bytes and 64-byte alignment. Reopen the final USDZ, compare its layer contents against the edit in memory, then check the actual interpolated meshes, material bindings and renders for each LOD.

### 3.1 基準變更與機構驗收

- **Video registration**. Separate parked, airborne and transition poses. Fit each camera from fixed landmarks independent of the moving silhouette. Check the landmark locations on the full frame and keep the original presentation timestamps. Mark cuts, dissolves and occlusions. Keep unused frames for validation and report residuals on matched frames before and after the edit. A mirrored return is an animation assumption unless independently observed.
- **局部視圖配準**：視圖缺少可共用的標示基準時，可用與待驗輪廓分離的同名實體特徵作局部配準；只解有足夠約束的自由度，記錄原圖座標、殘差與不確定性，不以模型或待驗輪廓殘差反調，也不外推為全機基準。配準後仍不一致的輪廓須保留其來源衝突。
- **先辨識物理特徵**：圖紙註冊錨點、板邊、孔中心、轉子平面與固定殼體端面各自命名。修正某軸心不代表整個宿主外形都應平移；沿依賴關係重新檢查相鄰罩殼、整流圈、進氣口、開口與樞軸。描的是蒙皮、加強板、孔緣還是後方零件須由其他角度確認，不能把重疊線條當成剖面凹陷。共用縫線的墨跡只定位接縫，不能推出零運動間隙；估計的間隙與壁厚須獨立標示。
- **檢查實際接合面**：銷軸要穿過真正的孔，並核對徑向間隙、軸向咬合與端部保持；畫一個圓盤、墊圈或遮住穿透不算接合。靜態貼合須驗證面內間隙的連續界與接合區投影覆蓋的完整、唯一性，不能只看頂點；同一投影下的單值三角網格高度面，可共同細分兩側三角形後取各交片頂點的間隙極值，並同步分割相鄰邊緣面以維持共享邊。布林運算後重查封閉性、面朝向、薄長三角形、法線與材質邊界；保存不應改動的外形站位，不能靠平滑著色藏起相交或裂縫。
- **以機構約束驅動**：連桿兩端都附著於其接頭，剛性連桿長度保持不變；作動筒的兩端、桿／筒分離、伸縮量與限位同時成立。起落架收放、緩衝壓縮、輪胎轉動、煞車反力架及艙門各有對應父子關係；槳葉變距軸獨立於轉子自轉軸。USD／Blender 的 Z-up 與 GLB 的 Y-up 轉換後重測實際軸向與角度，任意 metadata 向量不會自動跟隨網格換基底。
- **Support and driven motion**. Separate rigid bodies, passive joints, driven channels and assumed stops in the exported game rig. Compare axle travel, tyre deformation and strut stroke in airframe coordinates under the same ground input. Hold the stated supports and drives, release prescribed follower angles and check for remaining freedom. Test any free mode against a virtual ground reaction and a small finite pose change that preserves link lengths. Recheck the moved meshes for crossings. For a door follower, test whether the driver determines a unique pose on its continuous branch, including at closure. A render, joint alignment or collision test alone cannot establish a load path. Record unmodelled restraints and avoid drawing conclusions about real hardware from this test.
- **Hidden pivots and travel**. Compare the visible stroke against multiple candidate centres in the same registered view. Label the chosen hidden joint as an inference. Fit each rim independently on the reopened mesh and inspect the assembly from a second axis with occluders faded. When a game animation requires one-way travel, check the interval between keys too. For two piecewise linear centres, split at the union of their knots. On each interval let `q0` and `q1` be their relative positions. The maximum derivative of half the squared separation in normalized time is `dot(q1, q1 - q0)`. A nonpositive value within numerical tolerance verifies shortening or a hold. Check the reverse separately. For non-linear world paths use an appropriate continuous bound or state the sampling limits. This verifies animation geometry only.
- **掃掠整個裝配**：先測停放／零位，再測過渡、端點及可能同時發生的動作，包括可動件對固定蒙皮、艙口、進氣唇與其他組件。不能因共用骨架或初始姿態已相交就自動豁免；允許接觸的對象須有具體機構依據。列明實際納入的零件、篩選規則與動作範圍，不能把具名局部檢查描述成全機碰撞驗證。固定取樣須說明覆蓋的狀態；可計算時用連續掃掠的保守界。正的間隙下界可證明該模型在相應範圍內不相交；負的保守界只表示尚未證明安全，須定位實際干涉，不能直接當成穿透深度。
- **失敗必須阻止驗收**：無效作動筒／連桿解、超行程、脫離接頭或不允許的相交應使檢查失敗，不能只印出結果、截斷數值或用「解無效」繞過斷言。適用時以已知失敗的姿態確認檢查確實能攔截缺陷。零件通過後仍要重測完整匯出裝配與各 LOD，不能以局部成功掩蓋外圍固定件的干涉。執行 Blender 腳本時指定 `--python-exit-code 1`，讀取實際輸出；預設退出碼不足以判定 Python 腳本是否成功。
- **目的程式驗證**：需要模擬器動作時，從其實際載入與指令路徑驅動同一匯出包，量測頂點、鉸軸、銷孔、輪軸和門緣是否按約束運動。資產格式驗證、Blender 預覽、骨架或 metadata 存在各有用途，但均不證明目的程式已執行該動作；純模型任務可交付明確標示的模型驗證範圍。

### 3.2 太空載具與複雜多機構裝配（以 HST SM4 為例）

- **子系統功能模組分解**：軌道載具與複雜航太器須依真實機構與外圍硬體拆分子系統，不能只建粗糙包絡剪影。以 [`vehicles/hst`](hst/Cargo.toml)（`vehicles/hst/tools/build_hst_usd.py` 生成 `vehicles/hst/assets/hst_sm4.usda`）為例：將機體拆為 `AftShroud` 設備艙與可開啟檢修門（含散熱器、`FhstBaffles` 星象儀遮光罩、抓握夾具 `GrFixtures` 與 `EvaHandrails` 扶手）、`SSM` 十隔艙設備環、`ForwardShell`／`LightShield` 遮光罩（含漸縮頸環、內部光學擋板與磁力矩棒）、鉸鏈式 `ApertureDoor`、雙翼 `SA3` 太陽能板（`SolarArrays/Port` 與 `Starboard`）、雙 `HGA` 伸展臂與碟盤（`HGA/PlusZ`、`MinusZ`），以及高細節機械對接介面（如 `54"` `LIDS`/`SCM` 或 `APAS-95` 外環、捕獲環、導引瓣片 `GuidePetals`、靠泊卡爪、反光鏡與對接光學靶標）。
- **可重用介面模組化與 USD 契約**：將對接環（docking collars）、捕獲環（capture rings）、導引瓣片（petals）、撞擊板（striker plates）及機械臂末端效應器標準化為共用參數化裝配體，供不同軌道載具複用。Stage 標頭明確鎖定 `metersPerUnit = 1.0` 與 `upAxis`，並以基準 prim（例如 `/HST/SCM/DockingReference`，以及機械臂 `Shoulder`／`Elbow`／`Wrist` 關節樞軸與固定 `xformOpOrder`）定義座標系與轉軸。最終由 Rust 契約測試（如 `vehicles/hst/src/usd_contract.rs`）執行 SHA-256 雜湊、必要 prim、尺寸包絡及關節 `DMat4` 變換驗證。
- **運動包絡與干涉驗證**：所有鉸鏈與展開機構（檢修門、孔徑門、對接導引瓣片、太陽能板驅動軸、機械臂連桿）都須驗證開啟、過渡與收攏／停放姿態的掃掠包絡（sweep envelopes），確認全行程對主艙體、扶手與相鄰附件皆為零網格穿透。

---

## 4. 飛行動力學 (Stage 4)

### 4.1 質量
`emptywt` 用基本空重（含固定武器），其餘以 pointmass 分列：`pointmass[0]` 為**酬載槽**（飛行員），試飛工具調整它來達到試飛卡總重。燃油按真實油箱分列並指定 `<feed>`。manifest 的元件質量須與 JSBSim 重量一致。

### 4.2 渦輪增壓活塞發動機
JSBSim piston 以「每檔一個固定壓比 × 油門」建模增壓器，`ratedboost` 為調壓器上限：
1. `ratedboost = MAP_rated − 29.92 inHg`；起飛／戰鬥壓力用 `takeoffboost`（油門 > 0.98 才開放）。
2. **以多檔增壓代替連續廢氣門**（P-38G：3 檔，6,000 / 15,000 / 24,700 ft 自動切換），使低空油門可從怠速連續調到額定。
3. **最高檔額定高度**由臨界高度以上的進氣壓力衰減反推（P-38G：30,000 ft 得 36 inHg）；`ram-air-factor` 調低（0.2），因為臨界高度以上受渦輪轉速限制。
4. **增壓充氣加熱**：在 FCS 計算壓氣機出口溫度（η_c 0.65）與中冷器效率（0.5），以 `T_amb/T_charge` 縮放 `volumetric-efficiency`；同一溫度即化油器進氣溫度表讀數。少了這步，同進氣壓力下功率隨高度多出 30% 以上。
5. **自動混合比**：JSBSim 當量比為 `1.3 × mixture × p0/p_amb`；FCS 依手柄檔位寫入 `mixture-pos = φ/1.3 × p_amb/p0`。
6. 最後只用 `bsfc`（實為指示比油耗）縮放絕對功率，對準試驗的每發 BHP。

### 4.3 螺旋槳
- `vehicles/tools/propeller_bem.py` 從 `design/<prop>.json`（槳葉數、直徑、弦長與厚度分佈、設計進距比）生成 `C_THRUST`/`C_POWER(J, β_0.75R)`；`eta` 輸出用於檢查最高效率（WWII 金屬槳約 0.82–0.86）。
- **BEM 的適用範圍**：低進距比（J < 0.3，起飛滑跑）不可靠，靜態 Cp 只有 NACA TR 640 5868-9 實測的 40–75%（`propeller_check.py` 的 `STATIC_CP_RATIO`）。定距槳因此用 `propeller_measured.py`：J < 0.3 取 TR 640 實測表並加 TR 684 Fig. 18 的槳尖馬赫修正（實測在槳尖 M≈0.5，C172 靜態約 0.7），高 J 用 BEM（設計檔的 `bem_above`），中間線性過渡。`scripts/check-propellers.sh` 確保每張出貨表可由設計檔重生。
- 試驗報告的槳葉角若在其他半徑（42-12687：42 in 處 22.7–57.7°），依扭轉換算到 0.75R。高速槳尖馬赫損失用 `CT_MACH`/`CP_MACH`。
- **定速調速器放在 FCS**：內建的 `pitch -= ΔRPM·dt` 在配平迭代中振盪。螺旋槳保留 `minrpm`/`maxrpm`（內建調速器只在生成時的穩態求解起作用），FCS 以 `propeller_bem.py ... beta` 的反演表 β(J, Cp) 前饋求槳角（前饋功率取軸功率與「進氣壓力可提供功率」較大者），加慢速 RPM 積分修正，輸出到 `propulsion/engine[n]/blade-angle`。**必須公開 `propulsion/engine[n]/governor-rpm-req`**，試飛工具以此判斷定速槳。
- 順槳由 FCS 積分器驅動槳角到 87°；風車阻力與不對稱偏航由螺旋槳模型自然產生，不另寫阻力表。

### 4.4 氣動
- 失速 CLmax 依試驗失速 CAS（非 IAS）與重量反推；襟翼增量分開調。
- 冷卻風門阻力只計**超出試驗時中立位置**的增量。
- 槳後被吹的機身零件以螺旋槳誘導速度計滑流阻力（TR 640 p. 23；`propulsion/engine[n]/prop-induced-velocity_fps`），不用自由流動壓。
- 無俯衝恢復襟翼機型需 Mach tuck 與尾翼效能衰減；無助力副翼依動壓衰減滾轉權限。

### 4.5 校準原則
1. **先加有來源的物理，再擬合**，順序：實測螺旋槳表＋槳尖馬赫 → 滑流阻力 → 發動機兩點校正（廠商全油門曲線的兩個轉速，如 Lycoming 2,300 與 2,700 rpm）→ 手冊技術（起飛「機尾略低」、在 VLOF 離地；全富油／最佳功率／EGT 貧油程序由試飛工具照手冊飛）→ 最後才擬合少數參數（CD0、誘導阻力因子、弦長比例），並聯合重擬受同一修正影響的列。
2. **每個值標為 sourced / fitted / assumed**，寫在設計檔的 `provenance`（範例 `vehicles/c172s/design/mccauley_1a170e_jha7660.json` 與 `vehicles/c172p/design/mccauley_1c160_dtm7557.json`，另有 `stand_in` 與 `not_met`）。被擬合到某列的參數不得再把該列當獨立證據。
3. **不放寬容差、不加無來源的修正係數**。無法同時滿足的列寫入 `performance/validation.json`（`passing`、`failing`、`failing_checks`、`known_table_steps`）；測試逐列比對紀錄，列的結果改變而紀錄未更新即失敗。
4. 排查偏差時逐一以量測排除假說（離地速度、摩擦係數、手冊裕度、工具本身），再動模型。

---

## 5. 大氣資料、儀表包與座艙 (Stage 5)

### 5.1 分層
| 層 | 位置 | 職責 |
|---|---|---|
| 物理與機構模型 | mbd 倉庫的 `mbd-airdata`（`no_std`） | ISA、可壓縮皮托關係、管路延遲、靜壓位置誤差、各儀表機構與指針二階動態 |
| 契約與信任 | mbd 倉庫的 `syspack` | `PitotStatic` 裝置、`instrument_pack` 引用、`kind: InstrumentPack` 與 `instruments.json` 驗證、零件 pin |
| 載具 | `vehicles/<id>` | 皮托靜壓裝置位置、PEC、引用哪個儀表包、座艙面板座標框 |
| 共用儀表包 | `instruments/<pack-id>/` | 儀表清單（真實型號、量程、非線性刻度、色弧、機構常數、儀表誤差）、預設面板佈局；多機共用 |
| 顯示 | Indicate 倉庫／3D 機械儀表幾何 | 只消費狀態（指針角、讀數），不計算物理 |
| 設計 | ace-rs 倉庫 | 新設計時估算 PEC、選擇儀表包並輸出上述資產 |

### 5.2 位置誤差 (PEC)
`performance/pitot_static_calibration.json` 每條襟翼曲線為 `{kias, kcas}` 點，`kias` 為**水柱空速**（只含位置誤差）。試驗範圍外的點在 `reference_document` 中標示為假設。

### 5.3 儀表包
儀表包本身是 syspack：`kind: "InstrumentPack"`、`dynamics: "None"`、`devices: []`、一個 `panel` 元件，以及資產 `instruments.json`（schema 在 `syspack::instrument_pack`，`deny_unknown_fields`）：
```json
{ "instruments": [
    { "id": "airspeed", "name": "AAF airspeed indicator, 0-700 mph",
      "bezel": "ThreeAndOneEighthInch", "source": "pitot_static.pitot_static",
      "needle": { "natural_frequency_rad_s": 12.0, "damping_ratio": 0.7 },
      "markings": [ { "Radial": { "at": 420.0, "colour": "Red" } } ],
      "kind": { "Airspeed": { "units": "MilesPerHour",
                "scale": [ { "value": 0, "angle_deg": 0 }, { "value": 700, "angle_deg": 345 } ],
                "instrument_error": [ [95.0, 2.0], [115.0, 2.0] ] } } } ],
  "layout": [ { "slot": "flight_left", "instrument": "airspeed", "offset_m": [-0.10, 0.05] } ] }
```
- `kind`：`Airspeed`、`Altimeter`、`VerticalSpeed`、`PressureGauge`、`Tachometer`；刻度為單調的非線性 `scale`，色弧／色線用 `markings`。
- `source` 綁定語法封閉，打錯即載入失敗：`pitot_static.<裝置 id>`、`engine[n].<量>`、`system.<路徑>`。
- `name` 只寫能查證的型號；查不到時寫功能與量程，不編造型號。範例：`ga-analog-six-pack`（C172）、`usaaf-1943-fighter`（P-38G）。

**歷史儀表復用**。先查同時期的共用包，例如 [USAAF 儀表與固定圖稿索引](../instruments/usaaf-1943-fighter/PROVENANCE.md)。依下列順序核對。

1. 每個 `instruments.json` 的 `id` 和 `artwork.json` 的 `fixed` 鍵，在隨包雜湊的 `PROVENANCE.md` 各列一次。列出名稱、圖號／頁碼或實物連結、可見特徵和適用限制。區分原裝證據、同款實物、同時期類比和推定；資料不足時保留功能名及未知項。`source` 是模擬訊號，史料另記。測試從載具實際釘住的包核對索引涵蓋率、重複鍵和來源連結。
2. 沿 `id → layout.instrument → layout.slot → profiles[].slots` 找到刻度與圖稿。復用時一併核對字型、指針順序、旋向、樞軸、單位、量程與非線性。左右發動機或多針共用錶面時逐一驗證訊號。固定圖稿可裝在活動圓片上，應分別註明圖稿、機構和即時讀數的來源。
3. 依目標批次重新校核孔距、安裝面、突出量、照明、色弧、校準和失訊狀態。孔位取自原板時，另用裝機照確認儀表與支架。收藏者補裝的錶面、其他批次的機構和原機的管路誤差不得直接套用。油箱等多路訊號依受裝機的飛行模型順序綁定，機構與錶面共用同一對照表。切換機型時逐針比對來源讀數，並以左右不同的輸入查出接反。修改共用資產後，重測引用它的每個載具。

### 5.4 載具端綁定
- `syspack.json` 的 `devices` 加 `PitotStatic`（`pitot_body_m`、`static_body_m` 為前-右-下座標，`probe`、`total_line_tau_s`/`static_line_tau_s`）。
- 頂層 `instrument_pack: { "id", "version", "manifest_sha256" }` 釘住儀表包；`LoadedSyspack::load` 驗證 pin，並檢查每個 `pitot_static.<id>` 對應到本機裝置。
- 修改後依序 rehash：先 `instruments/<pack>`，再引用它的載具（`syspack_rehash.py` 會刷新 pin）。
- 驗收：`crates/sim-pack/src/instruments/tests.rs` 在 127 mph CAS 重現 42-12690 報告的 115 mph 指示。新機型加入同類「試驗報告一列 → 指示讀數」測試。

### 5.5 座艙與儀表原則
- **不重複濾波**：機構延遲與儀表誤差只在 mbd 機構模型；值→角度只在顯示層；指針只接角度。沒有訊號就顯示 OFF，不假設 0。
- **錶面與字體**屬於儀表包：刻度、標記、指針與錶面字樣在包內宣告，字體以雜湊釘住的資產引用，不寫死在載具或渲染器。
- **面板佈局**由現存實物面板或照片量測孔位（§7.3 反投影），來源只引用 URL；查不到的項目列為未知，不補想像的儀表。
- **操縱件**以關節（軸、每單位行程）由 FDM 的**指令**而非舵面位置驅動；無來源的行程寫成具名的假設常數並註明。
- **封閉座艙須隨附艙內日光表**：環境遮蔽只表示附近有無遮擋，不知道窗在哪裡；沒有 `.light` 表的座艙會被均勻打亮，看起來像黏土模型，朝上的淺色座墊還會染上天空的藍紫色。幾何、窗框或內裝材質改動後，以 `regenerate_light_tables`（C172S、C172P、P-38G）或 `regenerate_wp3d_light_tables` 重算，並檢查儀表板由上而下、座椅與地板交界處是否有自然的明暗過渡；`scripts/stage-hangar.py` 也須列入新表。
- **內襯封閉性用射線測試，不靠截圖**：內襯、窗框飾板、隔框與地板各自看似完整，交界處仍常留縫，從座位看得到外蒙皮背面。從每個座位眼點與客艙走道向整個球面發射密集射線，先碰到外蒙皮而非內襯、玻璃或門即為漏光，列出方向與站位逐一補齊；殘留的容許數寫成測試上限。射線只計入渲染器真正會畫的面：單面零件從背面看會被剔除，把背面也當成遮擋就會漏掉真實的漏光。同時測內襯不穿出蒙皮：收縮內襯應朝機身軸線而非逐頂點法線，否則在窗角與壓平的艙頂會穿出。範例見 `vehicles/wp3d/src/tests/enclosure.rs`。

---

## 6. 閉環試飛 (Stage 6)

### 6.1 試飛卡 `performance/poh_benchmarks.json`
- `stalls`：`target_kcas`、`target_kias`（水柱 IAS，與 PEC 一致）、重量、襟翼、坡度。
- `climb_points`：高度、重量、`climb_kcas`、`target_fpm`；增壓機加 `target_map_inhg`，額定轉速低於調速器上限時加 `target_rpm`。
- `climb_time_points`：試驗只給爬升時間時用；起訖高度、重量、空速排程（`climb_kcas` + `climb_kcas_per_1000ft`）、進氣壓力與轉速、`target_min`，可選 `from_brake_release`（由放剎車起算，先飛起飛段）。以每 1,500 ft 一階的穩定爬升對能量高度積分。
- `cruise_points`：高度、重量、`target_rpm`（曲軸轉速）、`target_ktas`；增壓機加 `target_map_inhg`。
- `takeoff_points`（手冊短場距離）、`static_runup`、`empirical_segments`（§1.5）、`handbook_configuration`。
- `rated_bhp` 為全機總額定功率；`reference_document` 寫明報告編號、版次與適用序號。

### 6.2 試飛工具的行為（`crates/sim-pack/src/calibration`）
- 每個有動力的試驗點**使用新載入的模型**，不帶入前一點的發動機、調速器或燃油狀態。
- 油門、混合比、螺旋槳手柄寫入**每一台發動機**（`fcs/*-cmd-norm[n]`）；不帶索引的名稱只作用於 0 號發動機。
- 定速槳以螺旋槳手柄保持 `target_rpm`、以油門保持 `target_map_inhg`；定距槳以油門保持 rpm。
- 爬升：60 s 飛行、最後 15 s 量測**能量高度** `h + V²/2g` 的變化率。
- 平飛：以 6 s 為一段持續飛行，直到相鄰兩段平均真空速相差 < 0.05 kt（至少 30 s、最多 600 s），取最後一段；固定飛行時間會讓結果取決於起始速度（`tests/level_speed.rs`）。
- 起飛（`takeoff.rs`）：煞車全功率、鬆煞車、依手冊短場技術抬輪，量滑跑與 50 ft 距離，離地速度有守護測試。

### 6.3 指令
```sh
# 全卡（Markdown 報表）
cargo run -p ironbird -- --mode calibrate-dir --package-dir vehicles/<id>
# 全卡逐列列印（改 FDM 後逐行比對）
cargo test --release -p sim-pack --test card_report -- --ignored --nocapture
# 回歸測試
cargo test --release -p sim-pack --test p38g_flight_test
cargo test --release -p sim-pack --test n642sp_calibration_workflow
# 發動機工作點探針（調參用）
cargo test -p sim-pack --test p38g_flight_test engine_operating_points -- --ignored --nocapture
```
調參順序：先用探針對準每發功率與進氣壓力（§4.2），再看平飛速度（阻力、螺旋槳效率），最後看爬升、起飛與失速。每次修改 FDM 後先 rehash。

---

## 7. 視覺 (Stage 7)

### 7.1 外部表面原則
- 塗裝與標記以**圖紙站位或網格量測的錨點**（機首、翼前後緣、尾桁站位）定位。優先在實際蒙皮上分割材質或烘焙紋理，圖案跨剖面與接縫仍須貼面。多視圖遮罩求交前，先區分實際材質分界與宿主剪影；剪影用於約束幾何，不能把描線誤差裁成連續塗裝中的假缺口。以網格分割材質時，邊界須與實際三角形求交，不能以重心判斷後整片著色；驗收同時檢查目標區域覆蓋與相補表面的保留。數值容差施於預定邊界，不以細碎殘差的厚度代替位置誤差；若引擎需要貼花偏移，依深度精度採最小必要值，近景檢查漂浮、穿透、假陰影與閃爍。雷達罩的外形屬於結構；其顏色分界不得靠疊一個近似形體實現。
- **門縫、艙蓋縫與面板線畫進蒙皮，不疊細管或細條**：浮在曲面上的細幾何在中遠距小於一個像素，會斷成虛線，近看又穿插。以站位、圓角與縫寬在蒙皮著色中畫暗縫；真正的開口才切網格。
- **字樣隨單機與年代核對**：記錄大小寫、筆畫／襯線、數字變體、字距、弧面扭曲及左右側差異，不能全機共用一個「軍用字體」就算符合。先校正照片透視，再比字形輪廓；現成字體無法吻合時可從清晰照片描矢量輪廓，保留出處與不確定區。以可換字體／圖形及側別的塗裝資料描述，確認授權可隨資產發佈；正反側都要測試讀向，不鏡像文字。
- 顏色寫**規範名稱**（如 OD 41、Neutral Gray 43），RGB 標為近似；查不到的標記不畫，列為待查。
- 面板線與維修口從適用圖紙和多角度實物照片描出，以可重跑工具生成並對站位核驗；不同面板的縫寬、鉸鏈與鎖扣有區別，不用通用網格代替。金屬、塗漆、介電罩、玻璃、橡膠和熱影響區分開建材質，以照片約束粗糙度、透光、刷紋與磨損；黑白照片只判斷對比與輪廓，不判斷色相。烘焙後重新載入成品，確認共用材質及未併入貼圖的可動件沒有殘留烘焙用的自發光材質。
- 新增局部材質或貼圖時，逐一從完成合成的各塗裝讀取宿主底色、金屬度與粗糙度，保留未標記區域的外觀；不能從某一單機 GLB 複製數值後套用到所有 USD 變體。重新匯入後核對渲染器實際綁定的材質及其參數，不能只檢查材質名稱。
- 參考照片原檔放在庫外；最終模型所需的貼圖僅在具備重發權時列入包資產，保留授權與出處。程序化表面在建置時產生。

#### 同型機的儀表與光照
- 單機只換儀表組時，先劃清共用件與替換件。遮光罩、燈條、操縱機構與固定附件只生成一次；各單機圖層限於開孔板、儀表、該板的斷路器與標牌。不要讓同材質的合批網格覆蓋共用件。合成各尾號後逐一核對共用網格、材質與關節。
- 以已知外框和固定螺絲解算相機，記錄原圖像素、畸變模型、安裝深度假設及誤差。另一張照片可用螺絲定位相機，保留待驗儀表的角點，逐件報告重投影殘差。共面特徵無法單獨決定機身站位與傾角；遮擋的角點不計入驗證。
- 逐頂點烘焙的面板在開孔間均勻分格，孔緣加密，檢查最長邊與最小內角，避免光照沿狹長三角形拉成條紋。以專用螢幕路徑區分影像和印字。關機時保留黑色反光玻璃，影像面在接光、遮光、間接反射與讀寫光照表時都排除，印刷錶面及標牌則保留。儀表組不同會改變共用件的陰影，須依實際裝配分別烘焙，匯入塗裝也要選對來源。

#### 172S 的共用機體與可重建細節
- 保留 172P 與交通機共用的 `c172.usdc`。172S 的 `c172s_airframe.usda` 依強到弱掛入 `c172s_skin.usdc` 與 `c172s_detail.usdc`，尾號根圖層再疊上自己的 `<tail>_panel.usdc` 和塗裝。依 [172S 重建與驗收步驟](c172s/design/visual.md) 在候選套件作業。同一網格的頂點、面、法線與邊界由同一圖層產生。玻璃與外框歸蒙皮，內窗框歸座艙。更新開口時，將有序的邊界點依機體座標、以公尺記入 [station_openings.json](c172s/design/station_openings.json)，再用 `build_detail.py` 生成座艙與兩套儀表板。只覆寫頂點會使舊三角面跨過新開口。
- 座艙與蒙皮分開修改時，記錄共用開口曲線的版本。用玻璃邊緣的下一排點計算切線，沿機頂截面限制內襯高度。從機外與機內複查接縫，並以頂點、邊中點和三角形重心量測內裝與新玻璃、機頂之間的淨距。沒有投影落在曲面範圍內的取樣點另列。
- 變更機身站位時，以原廠站號及水線定軸，分別量結構面、開口與內裝淨距。剛體先連同相機平移，檢查投影及所有樞軸，再單獨調整曲面。硬邊兩側和端蓋可能共用座標卻不共用索引，須按相連零件套用同一變換。匯出後檢查原本重合的點有沒有分離，並重測整段行程。
- 移除弱圖層的重複網格時，先固定相機與所有控制位置，逐一展平各尾號的完整舞台。只改圖層分工，再展平並逐欄比對路徑、拓撲、點、法線、primvars、材質綁定與 `sim:` 屬性。強圖層只寫入部分欄位時，保留原有的變換、啟用狀態與群組定義，列出交接清單。先完成這項比對，再改形狀。保留另一產生器所匯入的函式，分別重建兩層確認介面。
- 將相機姿態和多張照片共用的表面點一起解算。保留一組未參與求解的視窗，再逐張重新渲染，核對偏差和配對數。0435 左門和 0467 行李艙門分別向外開了 0.949° 和 3.639°，先套用門軸轉角，再比對接縫兩側的塗裝。量風擋上緣時，分別記錄射線在外殼和完整座艙的第一個交點，避免把內飾條的邊當成玻璃的邊。
- 比對照片時，逐窗記錄原圖像素的偏移、中心射線命中的網格與毫米換算。斜視時在命中點的切平面求交，接近相切或穿過開口時標明限制。同一位置若同時涵蓋活動件和固定件，先分開檢視。保留全部視窗與兩版共有視窗的統計，避免因配對數改變而誤判改善。
- 重拍後以照片編號與視窗中心配對，分列保留、新增與失去的配對。逐窗保留同倍率的原照、模型與疊圖，標出實際比對的邊。射線穿過接縫而落在遠處時，不能用遠處的深度修正近處飾板。先檢查近裁切面是否截去旋鈕邊緣，再調整零件。
- 比對閃光燈近照時，先用已知高度的旋鈕估計光源與鏡頭的距離。兩版共用投影陰影遮罩、曝光和視窗中心，無法配對的視窗也算失敗。以相片邊界界定有效區域，另列原有亮度門檻的結果，避免把模型的黑色面板當成畫面外的空白。
- 同排印字用曝光較低的照片量筆畫中心線與字高，分別核對各字組的中心和兩端。比較材質時先把白色參照與樣本轉成線性光，再逐色相除。保留各表面與共用材質的差異，重新烘焙後核對陰影、反光與底色。
- 172S 座艙在量測座標中造形，僅於輸出時套用一次 [cabin_stations.py](c172s/tools/cabin_stations.py) 的安裝座標轉換。裝置的子件繼承安裝座，轉軸與法線只旋轉。門片、開口和結構站位留在機體座標。重開兩套 USD，以同樣轉換的相機核對內部標記，另驗接縫及門片行程。
- 門上的飾板、把手、扶手、袋口與窗框放在 `/C172/Airframe/Doors/{Left,Right}/Cabin` 下，固定側壁與踏板旁的文件袋留在機身。分別隱藏左右門及行李艙門，從外向內檢視門框殘件與行李艙透空。用機身各站位的內側半寬檢查地板、門檻、踏板底板與防火牆，三角面內部也要取樣。合成時確認外框有完整的面和材質，再計算光照取樣數。
- 用相片點雲檢查活動件時，先依該張照片的控制量套用原有關節，再報原位與活動後的距離。區分雲點到最近表面的距離、同名特徵的投影誤差與影像比對的有效視窗數。沒有可比視窗的照片不計為通過。
- 比對銘牌時，將印字寬度與貼圖留邊分開。逐字修正起訖點後，所有 `sim:inkEdges` 端點仍須在單位方形內，否則整塊銘牌會改用預設字型。從成像確認細字與標點，跨版本只比較兩版都能辨識的同一組字，另報各版的可辨識數。
- `skin.py` 只讀共用機體的鉸鏈基準，由站位資料建立全部玻璃、窗框與外蒙皮。不要讀取座艙網格，也不要在蒙皮層覆寫 `/C172/Cabin`。座艙層將隨門移動的內飾放在 `/C172/Airframe/Doors/{Left,Right}/Cabin`。用 `--inside` 將淨空截面和開口邊界輸出至套件外，交由座艙層對齊。檢查隱藏門片後的門框、密封條與行李艙內壁，再從兩種尾號的座艙檢查蒙皮背面。
- `airframe_map.py` 的 `map_point` 僅用於舊版中立姿態的世界座標，剛性件以安裝點呼叫一次 `rigid_matrix`。FS 沿水線向後量，WS 由中心向外量。新 `--inside` 淨空與邊界已在站位座標內，不可再轉換。`header` 是內側淨開口，`roofRetainer` 是前風擋上方的外壓條。
- [172S 外部量測表](c172s/design/front_features.md) 使用各承接面的座標。整形後再安裝，鉸鏈葉片相對銷軸定位，方向舵頂蓋使用鉸鏈局部座標。重建塗裝時保留與 usd 並列的 design 目錄，包含各機的色帶與字模定位表。分開報告保留點的鉚釘中心誤差與色帶邊緣誤差，並附上更換相機解算後的法向偏差。
- 前風擋是左右各有一個翼根缺口的單片玻璃。`beadLeft/Right` 沿缺口連接門柱頂端和上壓條；`bendLeft/Right` 是從下緣到翼根前緣的成形線，不是分片接縫。座艙應讀取新版開口，不可把舊網格的頂點序號當成新邊界。
- 172S 的主翼以 [wing.json](c172s/design/wing.json) 的 survey 為準。用有正負號的弦向分率平方根對應上下表面，在翼根與 WS 208 間依平面形插值，扭轉限於 WS 100.5 至 207。已定位的點只經一次座標轉換。用調查表的預測位移核對結果，不可再加一次位移。僅採用標為 `place` 的行，實測孔列沿原定位落回新蒙皮。
- 用 [import_wing.py](c172s/tools/import_wing.py) 由同版的剖面、介面和孔列表更新中立翼面。翼根整流罩和翼尖端面各用實測輪廓，向內接翼肋。以 `headerInside`、`headerOutside`、`lipInside`、`lipOutside` 與兩側 `notchInsideLeft/Right`、`notchOutsideLeft/Right` 交接天花板和飾條。分別檢查含內裝及隱藏內飾的斜視、正視與駕駛視角。用固定相機保留內外射線的差值與遮蔽記錄。
- 近拍翼下導軌時，先用多個共用鉚釘、油槽排水閥和翼梁接縫確認左右翼及視線方向，再以相反視角交會區分固定捲邊與襟翼上的開槽。
- 合併實測鉚釘和等距孔列時，先保留實測座位，再按實際帽緣距離檢查相鄰格及跨網格的重複點。把導軌移到新承面後，沿全行程檢查滑輪、折邊和鉚釘。
- 照片量得的停放角只繞量測軸旋轉一次。另以合成後的套件驗證控制指令造成的平移和旋轉，並沿全行程比較滾輪中心與軌道中心線。
- 先用銘牌序號篩選零件目錄圖與適用範圍。左右舵面的共同停放角須經多架同型機收起時的後緣投影驗證，才可寫入中立形狀。
- 以跨視角輪廓約束風擋鼓度，再用高光帶定位彎折。核對燈罩與蒙皮的共邊及內部反射杯與折邊的間隙。
- 兩個尾號及共用機體疊在基底層後，量測局部 X 軸、樞點與各鉸筒的偏差。襟翼用同一 `flap_angle` 驅動滑軌位移及鉸鏈旋轉，避免重複套用旋轉。檢查中間角度和端點，分列軌道、支架、推桿及固定翼的最小間隙。
- 用合成後的三角面逐格檢查翼根和座艙頂的高度與轉角。除固定間距的網格外，再從風擋上緣起算一次，避免漏掉落在兩條剖線之間的折痕。
- 在候選目錄以 `check_screen.py <蒙皮 USD> <inside JSON>` 核對兩側彎曲方向、翼根穿插和膠條間隙。可加 `--controls <量測 JSON>` 另驗相片。以 `check_fairness.py <尾號 USDA>` 檢查縱向剖線，須包含 FS 228.687。外形和照片結果分開記錄，不能用一項代替另一項。
- **內外開口交接**：先核對玻璃修訂號、邊界點的順序、單位和相鄰網格列。玻璃彎折線不一定是密封條的路徑。更換拓撲後按實體特徵重新配對，逐段量門板分縫和頂篷內緣。合併後從行李艙內確認外殼的備用內壁沒有封住延伸艙。
- 鉸鏈軸線不等於翼弦線。用軸銷定位轉軸，以前緣、固定蒙皮後折邊及鉸鏈槽深獨立量出弦面偏距，再由後緣重求停放舵角。
- 先取未裁切的座艙淨空與尾錐頂線，再以 `skin_join.py` 合併固定尾翼與尾錐、移除翼根重疊端板及裁出接頭孔。結構件配合須以成品的實際孔緣核對。`check_skin.py` 僅在拓撲測試中暫封逐一匹配的孔緣，不得將測試封面寫回蒙皮。
- 蒙皮改動後用 `c172_livery.py` 重投兩套塗裝。按承接三角面裁切，避免油漆跨越門縫、檢修口和舵縫。登記號只投到尾錐，垂尾色帶分別跟隨固定面及舵面。鉚釘按所屬活動件合批。分別統計合成後的三角面、繪製頂點及實際烘焙的取樣點，納入該尾號的塗裝、儀表與載入時生成的幾何。以 `check_skin.py` 核對跨材質封閉邊、法線、附件貼合、內襯與操縱面行程，再以 `check_detail.py` 核對兩個尾號的 POH 站位、BOGEY 接地與眼點視線。
- 主輪彈簧支柱與附屬件以車軸端作為同一原點，`sim:hingeAxis` 的 Y 分量記錄從軸端到支柱內端的帶號水平距離。不要用護套或螺絲本身的寬度計算轉角。以左右輪不同的壓縮量核對護套、接縫、煞車管和固定件是否隨支柱一起轉動。
- 在機體根節點以 `sim:shareLightProbes` 明示共用受光取樣，讀取器只在同一零件內合併位置和法線接近的點。鉚釘批次以 `sim:omitOcclusion` 略過受光取樣，仍參與遮蔽。不能看零件名稱猜測是否共用。烘焙與載入須按相同順序選取代表點；改變頂點順序、分組或標記後，兩個尾號都要重烘，不能單憑表長相符判斷有效。
- 同步核對塗裝目錄、套件清單、內嵌與外部塗裝載入路徑，重算雜湊。USDA 小數寫出整數位，例如 `0.152`。Rust 讀取器可能跳過解析失敗的子圖層，僅根圖層開啟成功仍可能只見共用粗模。以 `both_skyhawks_compose_the_generated_exterior` 確認實際載入蒙皮和座艙，安裝後用 `regenerate_172s_tables` 單獨重烘兩套 172S 光照表。即使機體共用，不同儀表板的受光頂點和順序也可能不同；外來塗裝須沿用對應座艙的光照。以 `SIMULATE_C172_PACKAGE` 指定候選路徑，分別用 `SIMULATE_C172_TAIL=n642sp` 和 `n172sp` 執行 `render_c172_detail` 的灰模與材質檢查。
- 調整風擋、遮光罩或天線時，另跑 `uv run --script vehicles/c172s/tools/check_canopy.py "$d/candidate"`。對照 [風擋與天線依據](c172s/design/canopy.md) 以及 `windscreen`、`comm`、`vor` 近照。確認密封條、安裝座與翼面都貼合。
- 先用既有窗緣、頂棚內淨高、地板與座椅站位限制內裝。照片只能辨識形狀時，將厚度、藏在飾板後的固定點與左右對稱列為假設。沿視線核對遮陽板下緣、儀表開窗及選擇桿兩端；斜面上的底板、刻度與指針共用同一組局部軸，另量匯出後的長、寬、厚，避免把厚度擠到高度軸。
- 172P 沿用 `vehicles/tools/c172_upholstery.py` 的軟墊，172S 的 `seat_trim.py` 共用取樣與圓角函式。修改共用件時，另建未改型號的候選檔逐位元組比對。皮革縫線轉彎時讓加密的網格跟著彎，交會處做細褶；絨套用外形起伏表現厚度，近看的毛捲交給材質。烘焙射線沿法線抬高 10 mm，窄溝底部可能偏亮，須在重新烘焙後比對同張照片中的明暗。
- 用 `sim:relief` 指定皮革、織布、織帶、絨毛與磨耗（`leather`、`tweed`、`webbing`、`fleece`、`handled` 等，見 `Relief`），`sim:grainPitchM` 記圖樣間距，`ribbed` 與 `cellular` 另需紋理座標。同一作動組內仍須按材質拆分，核對合成後的材質綁定，避免小開關的鍍鉻件覆蓋整根深色軸。
- 機翼前緣基準只取固定翼面。翼面附件用 `wing_hardware`，活動蒙皮與其壓筋共用鉸鏈。修改站位後核對 `EYEPOINT`、三輪接地、支柱壓縮、塗裝貼合與飛行視角。安裝後重建內嵌 AO 表，再清除候選路徑設定重跑模擬器，確認交付版本與候選一致。
- [N172SP 儀表配置](c172s/design/analog_panel.json) 宣告分層錶面、接收機與安裝位置。兩尾號各核對註冊號牌與視線。僅 N172SP 比對類比儀表照片與 `approach_radios`、`approach_obs`、`approach_loss` 三種讀數。改動 Indicate 圖層時先[重匯資料並測試](../adapters/sim-indicate/assets/light-aircraft/README.md)。
- 172S 活動件要在組合後量測。將儀表板局部座標經安裝基準與座艙座標轉換一次，用固定鉸軸兩端驗證開度 0、25、50、75、100 %。配對儀表檢查交叉指針與軸帽間隙，動態字窗不留固定字樣。
- [N642SP 儀表配置](c172s/design/glass_panel.json) 以安裝面中心、傾角、外框及發光區尺寸定位，各數值註明來源與不確定性。每個 `Screen` 只含發光區四角，駕駛左上角對應 `st=(0,0)`。玻璃、外框及各可動件分開建模，旋鈕各環、按鍵與滾輪各自以軸心為原點。用 `check_canopy.py` 投影駕駛側操縱盤及遮光罩，再看 `main_display`。用 `fit_panel.py` 重算相機與保留點殘差。安裝後執行 `cargo test -p sim-maplibre --lib regenerate_172s_tables -- --ignored`，重新編譯，再核對兩個尾號的光照。
- 儀表面沿用 `…/<slot>/<instrument>`。活動底卡可置於 `…/<slot>/<instrument>/Card0/<paint>`，由同一個 Indicate 卡片通道決定旋轉、位移與可見性。重新佈局共用儀表包時一併核對所有引用它的套件雜湊，並檢查沒有 3D 儀表槽的同型機。

### 7.2 預設視角 `views/cameras.json`
- 列入 `syspack.json` 資產，由 `sim_pack::CameraViewSet` 解析；無檔案時依 JSBSim 翼展自動生成。每個視角有 `id`、`title`、`fov_y_deg`、`airframe`（`external` / `pilot_eye` / `cabin_window` / `hidden`）與 `placement`：`chase {back_m, up_m}`、`look_at {eye_frd_m, target_frd_m, up_frd}`、`cockpit_look {yaw_deg, pitch_deg, eye_shift_frd_m}`、`spotter {grid_step_m, lateral_m, height_m, lead_time_s, frame_span_m}`。
- `airframe` 同時決定繪製方式：`hidden` 是機載感測器，只在曝光時刻更新的裸光學畫面，沒有天空與天氣；其餘三種是操作者自己的眼睛，逐幀以視窗尺寸繪製，含天空、雲、雨與玻璃效果。艙內視角誤標為 `hidden` 會看到空白窗外。
- 位置為前-右-下、公尺、相對於畫出的模型原點。座艙視角以座艙契約的設計眼點為原點加位移，**不要把眼點複製進 JSON**。
- 戰鬥機基本組：追尾、僚機 3/4 後、低空前側掠過、側視、俯視、地面觀察、翼尖向內；座艙前視、瞄準具、各發動機、回望、儀表板特寫。客艙機加窗外視角。
- 近距離 `spotter` 的 `lead_time_s` 設 0，否則飛機被帶出畫面。

### 7.3 照片對齊（外部與座艙同一方法）
程式在 `apps/simulate-app/src/cockpit_rig/verify_shots/photomatch`，照片資料在其中的 `photos.json`（URL、授權、尺寸、起落架狀態、太陽估計、像素地標）。
1. **先解相機，把模型對齊照片**：使用已獨立核實、深度分散且不共面的結構地標（翼尖、垂尾頂、槳轂尖、輪軸；座艙用框接點、儀表板外框角），至少 6 個、最好 9–11 個。被修改的窗角、鼻部剖面等作為保留驗證點，不同時拿它們擬合相機再宣稱吻合。針孔模型由多個起始視點求解；有鏡頭／裁切資料時約束焦距、主點及畸變，沒有證據時不任意放開這些參數。先比對原檔尺寸、EXIF 與裁切／拼接資訊；經重採樣或拼接但投影未知的照片，不可直接用 EXIF 焦距推導像素焦長，也不能把單一針孔相機的擬合殘差全歸咎於模型。檢查左右手座標、相機高度、拍攝方向與視場。座艙照片可由設計眼點附近的頭部範圍起始（`cockpit_starts`）。記錄擬合點及保留點的逐點誤差；既有 1.6%／4% 對角線 RMS 門檻只能篩除明顯失配，不能證明風擋或剖面已達近景精度。
   - 手冊公布的艙門尺寸是淨開口。另從照片量門扇外緣、搭接量和圓角，檢查門扇開啟時的間隙。
   - 以照片本身求解時，先遮掉活動件，按整條同名點軌跡分出保留組。聯合求解靜止地標與共用鏡頭參數後，才以一組已知尺寸及固定點做整體相似變換。列出每張照片的連結數、深度分布與兩組 RMS。若一組特寫和其餘照片沒有共用地標，整組平移、旋轉、縮放都不影響重投影，不能用其低殘差驗證安裝位置。
   - 合成 USD 圖層若只覆寫點座標，須與下層的面索引和點序一起更新。先產生提供拓撲的圖層，再重建覆寫層，最後更新封裝雜湊。用正視及反向視角排查跨窗長三角形。近攝缺件時，先用相同眼點改取局部畫面檢查近裁切。另存座椅、遮陽板與艙蓋的比對姿態，交付前恢復預設姿態並重建相依圖層。
   - 同一鏡頭的照片聯合求解相機姿態、焦距、徑向畸變與共用地標，依裁切比例換算焦長。記錄每張的活動件偏角。放大原圖取螺釘中心、鉸鏈軸端與拼縫交點，分散於不同深度和畫面各處。圓角的輪廓切點會隨視角移動，不能當作同一實體點三角定位。
   - 先按同名點檢查哪些照片彼此相連，逐組記下定比例和定方向的依據。若兩組只共用一個視角，仍可繞該眼點縮放其中一組。從遠景補取同時看得到的接縫、翼根或天線座，再檢查解算矩陣的秩。保留驗證點後，同一實體點至少還要有兩條不同視角的射線。左右對稱的推定點與同側實測點分開計數。
   - 分開列出擬合點、未參與擬合的保留點、重建地標和成品網格的投影誤差。沿輪廓定距取樣，記錄被遮擋或無法配對的區段。以原圖像素報中位數、第 95 百分位和最大偏差。合成圖的邊緣吻合率須連同隨機吻合率判讀。單一視角、近共面或被水滴遮住的細節，即使殘差小也要註明限制。
   - 特寫只有同一平面的螺釘時，另找相鄰視角可辨認的漆面缺口或接縫交點，擴大取樣範圍。水滴、倒影和高光會移動，不用來解深度。漆面缺口只作定位，不必畫進塗裝。保留點的像素也不能拿來算相機初值、間距或深度先驗，再把同一點當作獨立驗證。
   - 用機身兩側相距遠的固定件，比較原始網格和模擬器的投影。兩端偏差方向相反時，先查座標軸、姿態、機翼撓度與起落架壓縮量。局部平移只適用於量測該位移的區域。保留原始眼點、物件座標和修正量，相機與地標一起移動不會降低重投影誤差。
   - 保持瞄準點不變，依序改變眼點距離和仰角，對照螺釘十字槽的投影。若同一顆螺釘的位移隨眼點改變，先以多組固定件標定擷取座標。原始模型的相機外參與送給擷取工具的參數分開保存，重投影用前者。改過相機或共用地標後，所有視角的殘差都要從座標重算。
   - 在看分數前固定視窗納入準則，只看原照判讀。只有閃光、水滴或反射的視窗另列；若同時有可辨識的線、輪廓或緊固件，仍須計入。保留兩版原始數字、篩選結果及共同視窗，另列新增和失配項。遮光罩等圓邊須從上、下兩側分別核對可見切線，再從座位和腳部斜看有無遮擋。
   - 以固定大小的視窗比對照片與畫面的邊緣方向，先用已知位移及不同照片校正，再記錄每區配對數、搜尋半徑、偏移方向及超差比例。沒有可靠配對的地方仍待查。先處理整片同向的偏移，再看同一接縫兩端是否反向。重解視角後保留原姿態，以同一批保留點及相同取景重測。
   - 外形、孔位及印字分別量測。每隔固定像素記錄輪廓到模型的偏差，字形和鏤空處還須反向量一次。區分單張照片射線與蒙皮的交點、多視角三角定位結果、安裝後的螺釘中心。活動面特寫先找出左右側和第幾個鉸鏈，按各張偏角還原至中立位後再比對孔距。
   - 鏡頭拉近後若同一排鉚釘仍對齊，門縫卻在兩側向內縮，先量門框兩側的曲率與縫寬。門扇開度不同時用固定框上的接點解相機。特寫與全景認出同一顆鉚釘，應共用一個三維點，同一張照片不可重複計數。修完仍以原取景重疊比對，另查未參與擬合的下緣與轉角。
   - 只在強圖層覆寫玻璃與內襯頂點時，先核對弱圖層的連通分量及截面排列。切蒙皮、移密封條與重算法線都用同一條新邊界。窗柱移位後，從內外兩側檢查通風口、底座和背板，避免同材質合批的固定件跟著整條窗框移走。
   - 潮濕蒙皮先在照片上標出輪廓、接縫，以及有接縫或至少三顆同組排列可確認的緊固件。比對前固定遮罩，近、遠偏差一律適用，並列原始和篩選後的結果。支柱兩側共用一組軸線參數，繫留環和支柱整流罩一起擬合，各相機仍由本張的機翼或機身固定點約束。
   - 修改翼根厚度或高度後，重新切出兩側翼肋間的橫截面，並用機頂和相鄰機翼的天際線殘差差值檢查。沿用未量測的機頂高度會在中央形成凹槽。
   - 全機外觀共用同一套相機網，先一次消除基準座標的平移和傾斜，再鎖定各張相機比較改動前後的輪廓。按照片標出遮擋與弱解，避免局部重解掩蓋形狀誤差。
2. **固定結構錨點**。記錄工程圖號、批次、站位原點、軸向、單位及圖面讀數。先用螺孔、框架交點等固定件解算，再以不同深度的保留點驗證。把孔距假設、遮擋、掃描縮放與原圖雜湊隨量測保存。拆下的儀表板可約束平面孔位，無法單獨決定裝機深度。依 §5.3 記錄每個儀表及部件的識別依據與信心。
3. **反投影放回模型**（`backproject.rs`）：自解出的相機經特徵像素射線與平面求交（儀表板平面、對稱面）、與網格求交（貼附於表面的標記與零件），兩張以上不同方向照片則三角定位（離開表面的零件）。用正面、側面、斜視互相約束，不能為吻合單張照片移動整個機翼或引擎。更新佈局後重新檢查保留點與剖面；3D 偏移先和相機／像素取點不確定性比較，再判斷是否是形狀錯誤，不把固定 0.15 m 套到每種零件。
4. **機械件看輪廓**：駕駛盤、操縱桿、座椅、開關盒、起落架等在對齊視角疊輪廓，逐件核對軸心、內外緣與遮擋次序並記錄尺寸來源。用同一組安裝點分別求各照片的活動姿態。檢查端點、中間行程與相鄰控制的獨立組合。剖視與完整裝配各出圖，列明隱藏的物件；保留機構差異和未解殘差。
5. **色調只在對齊視角比較**：以解出的相機及對應的直射／漫射照明渲染，與照片同區塊比較；曝光、白平衡、天空反射與鏡頭差異不能用來掩蓋幾何誤差。先以中性材質核對外形，再驗證材質。遇到疑似孔洞或相交的暗斑，先從實際匯出物以同視角的射線命中及材質／物件識別定位表面，再用中性材質與受控照明區分幾何缺口、材質分區及陰影／反射。
6. 照片引用來源與授權，參考影像放在庫外；只有具備重發權的圖案或紋理才可隨資產交付。渲染應匹配照片的受載姿態、輪門位置、槳葉變距與相位，不一律強制空中／順槳。相機落入地形先核對地面基準、單位與解算結果；純形狀比對可隔離地形，但不能把這種渲染當成實際停機坪接地驗證。

### 7.4 指令（`--release`，各 worktree 自己的 `CARGO_TARGET_DIR`）

啟動場景前，核對實際執行檔與啟動腳本支援的模式、載具載入方式、出生點及地形高度來源；預設或合成停機位與高度回退須明示，不能據此宣稱已驗證指定機場的停放與接地。

模擬器的視角測試位於函式庫。先跑 `cargo test -p simulate-app --lib -- --list` 核對測試名稱，再核對執行數與輸出檔案。指定執行檔可能只跑到零項測試。

下列包含 P-38G 的範例命令；選用前確認測試實際載入目標載具、最新匯出包與對應參考資料。其他機型的測試通過不能證明本機型準確；沒有適用測試時，直接對目標匯出物執行量測及渲染檢查，不為了跑範例而擴大任務範圍。
```sh
# 輪廓與尺寸標註（差異圖：紅＝只有圖紙，藍＝只有網格）
out=$(mktemp -d)
SIMULATE_VERIFY_OUT="$out" cargo test --release -p sim-p38g
# 與原圖對齊的正射疊圖、稽核截圖、情境截圖、每個宣告視角
SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_fidelity_audit_ortho_overlays -- --ignored
SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_fidelity_audit_shots -- --ignored
SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_p38_third_person_verification_shots -- --ignored
SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_vehicle_view_sets -- --ignored
# P-38G 座艙開篷，左右翼斜視、座椅上方及儀表近照。左右翼各用獨立的焦距、位置和三軸姿態，按原掃描長寬比以兩倍解析度出圖，量測前換回原圖像素。
# 左翼、右翼、正面依次用 p38_controls.json、p38_right_controls.json、p38_front_controls.json。
# 儀表原始矩陣在 p38_instrument_pose.json，照片指針另見 p38_photo_hands.json、p38_front_hands.json、p38_board_hands.json。
# p38_motion.json 是固定槳相位、逐姿態取樣的外部繪製矩陣（欄優先，公尺），並非飛行紀錄。離線檢視時將矩陣直接套用至同名零件，收輪時隱藏該姿態未繪製的起落架零件。
SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_p38_cockpit_references -- --ignored
# 以同次輸出的靜態 USD 和 p38g/design/cockpit_survey.json 重算裝機、拆板及外部框架。
uv run vehicles/tools/p38g_survey.py "$out/p38g.usda" > "$out/survey.json"
uv run vehicles/tools/p38g_sections.py "$out/p38g.usda" > "$out/sections.json"
cargo test --release --locked -p sim-pack --lib instruments::tests
cargo test --release --locked -p simulate-app --lib -- cockpit_rig::verify_shots::p38g::photo_views::tests
# 照片對齊：解算測試；渲染並列圖、疊圖、差異圖與 solutions.json
cargo test --release -p simulate-app photomatch
SIMULATE_PHOTOMATCH_DIR="${images:?請指定參考照片目錄}" SIMULATE_VERIFY_OUT="$out" cargo test --release -p simulate-app --lib render_photo_matches -- --ignored
```
應核對 `photomatch/solutions.json` 中的相片編號、數量及停放狀態。相機固定後用 `blade_tips_px_left_right` 的原圖像素分別求左右槳相位（三葉槳以 120° 為週期），不可見的一側記為 null。槳距來自模擬狀態，不能從槳尖方向推定。缺少的參考照片會被略過，測試成功不代表已比對全部視角。

截圖逐張目視：先確認目標機、版本、位置及視角正確，再檢查輪廓、剖面、窗框、可動件、表面貼合與材質。渲染命令成功、PNG 存在或載入測試通過都不等於視覺通過；空場景、遮擋、錯誤地形高度與近景穿透必須修正。需要場景驗證時，在指定機場核對座標、停機位及輪底對實際渲染地面的接觸，交付真實畫面並說明剩餘不確定性。修改一機的表面時，在相同相機、光照及確定性渲染條件下檢查其他機無意外變動（可用 `magick compare -metric AE`）。

### 7.5 寫實（Photorealistic）表面、材質與多視角驗收路線

- **先定座艙高度再做零件**。在同一機身座標系量門檻至地板落差和各站地板至頂襯的淨高，用匯出網格剖面核對後再定位儀表板、踏板及座椅。
- **聯合求解相機與外形**。先把可動件放回拍照時的位置。例如 0435 左門微開 0.949°，0467 行李門微開 3.639°。跨視角共用同一組表面點，分組留出視窗驗證，逐張重繪比較偏差與有效視窗數。再用自由視角查看原照片未約束的曲率和接縫。
- **分開量門縫與相機**。先用固定鉸座、框柱及分散的蒙皮特徵定相機。門扇繞銷軸旋轉，沿色帶邊緣的法向量斷差，再留鎖扣及異列鉚釘驗證。不同開度分批送圖，避免同一請求把開度套到別張照片。逐張列出清晰視窗數及原始誤差，另列相同中心的前後差，保留排除理由。
- **開口用兩次遮擋比對**。先單看玻璃、外框及蒙皮，再組合內襯檢查同一批射線。標明最先遮住視線的零件，區分參考平面交點與實際深度。兩層共用有序的開口曲線及一致的端點，量測所用的描點不再充當獨立驗證。
- **保留同一批比對窗**。聯合求解相機與零件前，逐張照片留出一半觀測。用原零件位置核對相機修正，再分列前後共有、新增和消失的視窗。輪廓改變而失配時，以原描點到投影輪廓的距離複核。透明件的射線要繼續追到玻璃外，並分別記錄內外遮擋。
- **固定相機後先求同名點的誤差下限**。兩張照片量到同一螺釘時，先保留原圖座標，去除鏡頭畸變，用對極幾何計算兩張圖同時滿足容許誤差的可能範圍。若誤差下限已超標，放大原圖後再各量一次，列出兩組座標、相機版本與下限。勿移動相機來抵銷零件誤差。另留三分之一的觀測點驗證形狀。
- **分層量銘牌**。把面板、開關座和字面各自的傾角與深度帶入投影，再逐字量兩端、字高和筆畫寬度。旋鈕遮住文字時，另取斜視圖檢查字形，在原視角保留遮擋註記。
- **讓短毛隨視距變化**。以物件座標的毫米間距分布毛根，讓附近的毛尖朝同一束聚攏。當筆畫小於一個像素時逐漸回到平均明暗。用側光檢查捲邊的短毛是否成排、穿透或浮起，再從座位距離看整片毛色。

- **先遮去會移動的同名點**。例如垂掛的操縱鎖會在近照中提供大量匹配，卻不隨儀表板固定。平差前按照片遮去移動物，保留原始點、排除理由及獨立驗證組。用同一鉸鏈分別投影開、關位置，將安裝姿態和照片姿態分欄記錄。兩條視線不能交會時，先查相片中是否看見同一面和同一角。
- **逐檔核對行程**。以同平面的螺釘間距定標，逐張量刻度、槽口和把手中心。首段較長時，可用等距滑移加離開首檔時的一次額外位移。共用同一樞軸與方向，逐檔檢查所有隨動網格，保留其他機型的原有通道。
- **在原圖尺度量毛料**。用相同範圍避開縫線和包邊，扣除緩變亮度後，分別記錄平均絕對對比和自相關半高全寬。彎面在物件座標取三維紋理，邊緣另以短纖維塑形。另從側面檢查纖維有無浮離表面。

- **同名點先分直接觀測與鏡像假設**。把同一顆螺釘在不同照片中的觀測綁在一起。左右對稱件可共用尺寸，另列鏡像約束。記錄直接觀測數、交會角與留出誤差。只有單列鉚釘、近乎平行的視線或沒有跨圖連結時，列出能量到的局部間距與尚未確定的安裝站位。停機照片另記輪胎受載、槳葉角度、舵面與艙門狀態。
- **沿蒙皮定位接縫與鉚釘**。先把放大圖的標記反算到原照座標，去除鏡頭畸變，再用拍照時的姿態與指定板件求交。開口處要辨認門扇、凸緣和背面。記錄同名點兩次命中的距離、視線夾角及兩射線的最短距離。若夾角極小，沿板面相差數公分也可能只差幾個像素。依可辨認的首尾與顆數排鉚釘，節距改變處分段。比對視窗時保留原圖像素和切平面毫米位移。輪廓沒有交點或同一視窗跨兩個零件時，另註深度假設和不確定性。
- **讓外殼能單獨組合**。軸心、輪軸和旋轉槳盤由外殼層定位，槳盤沿用底層拓撲時一併更新包圍盒。內裝只讀取已修正的開口座標。對細長天線加中間截面，保持軸向、錐度與端點，保留原長寬比檢查。按每個尾號的最終組合估算烘焙點數，實際數目由載入器確認。
- **按開口分組蒙皮與內襯**。外板、塗裝、玻璃、內飾與活動鉸節跟著門扇，門框、密封條及固定軸留在機身。內裝重建後重做分組，分別隱藏各扇門，從內外核對門檻與開口。用組合後的左右蒙皮逐站求交，扣除裝配間隙後取較小的半寬供內裝使用，另列無交點處。以相同裁切重拍前後兩版，逐圖列出可判讀視窗數、中位數、第 95 百分位與最大偏移。沒有可判讀視窗時保留空值。
- **分開記錄相機、零件與輪廓的誤差**。同一鏡頭共用焦距與徑向畸變，數位裁切另乘倍率。用已知尺寸定比例，在原圖像素座標聯合平差相機與同名點。逐張列出參與解算、留作驗證的點數及各自的均方根誤差。先篩過的匹配點只能用於內部檢查。另以組合後的 USD 網格量實物角點、旋鈕軸心與螺釘中心，報告水平及垂直偏移、中位數、第 95 百分位與最大值。疊圖縮放後的像素須換回原圖。重複紋路會使邊緣偶然重合，輪廓要沿同一零件取樣。
- **先解姿態，再改零件**。固定件定相機，操縱盤、推桿與滑軌座椅按照片分別解算。斜面上的銘牌、滑動軸、樞軸及法線須用同一座標轉換。遮光罩、玻璃和下緣小卡即使在正面看似齊平，也要用斜視圖檢查前後距離。只看得到單一平面時要標明深度限制。
- **查銘牌字形與貼圖座標**。先核對字型檔中實際選用的字集。若有一個字元缺字，整張銘牌可能不會寫入圖集。曲面銘牌要以完整四角取得長寬比，再沿曲面補點。以照片中文字兩端與大寫字高驗收，不能只比中心。
- **按實物間距選表面起伏**。短絨地毯可用 `fleece`，成束捲毛用 `shearling`，細粒皺紋漆用 `crackle`，`sim:grainPitchM` 以公尺計。毛邊輪廓仍由網格塑形。逐一組合各構型計算受光頂點；超出預算時可把螺釘、墊圈或滾花另分網格，設 `sim:omitCabinLight` 省略窗光取樣，保留遮光。重新烘焙各構型後再與同張照片中的白、黑參考面比較。

- **航太表面的線性 PBR 物理區間**：材質參數須採物理寫實線性空間與金屬／粗糙度分離，避免高飽和漫反射或塑膠感均勻高光：
  - **金色 Kapton／MLI 多層隔熱毯**：琥珀金（amber-gold）高金屬反射率（`metallic ~0.85–0.95`）配中低粗糙度（`roughness ~0.22–0.35`）與方向性微皺摺（micro-wrinkles）。
  - **銀色 Teflon／鍍鋁膠帶**：高金屬度冷銀色（`metallic ~0.88–0.95`）、低至中粗糙度（`roughness ~0.20–0.32`）。
  - **陽極氧化／機加工鈦與鋁合金對接環**：機加工金屬切削面維持高金屬度與中等粗糙度（`roughness ~0.30–0.40`），陽極處理深色結構件降低反照率並提高粗糙度以呈現倒角層次。
  - **霧白 Beta 布料與熱控散熱器百葉**：非金屬漫反射（`metallic ~0.0–0.05`）、中高粗糙度（`roughness ~0.50–0.70`），避免白片過曝。
  - **碳纖維複合材料伸展臂**：低金屬度深炭色，以微細編織粗糙度調變各向異性高光。
  - **GaAs／Si 太陽能電池陣列**：深靛藍電池片搭配細銀匯流排柵線（busbar grids），並覆蓋玻璃蓋板鏡面高光（`roughness ~0.14–0.22`）。
- **從程序化材質色邁向寫實烘焙與物理照明**：
  - 幾何與 UV 穩定後，為機體展開不重疊 UV 並烘焙 `ORM`（`Occlusion / Roughness / Metallic`）貼圖與切線空間法線貼圖（MLI 皺摺起伏、鉚接蒙皮接縫、隔熱毯壓紋）。
  - 標牌、註冊號與 COAS 光學對接靶標等文字／符號貼花，統一經由渲染器的烘焙塗裝管線（`SkinTextures` / `KIND_SKIN`）疊加，確保與宿主幾何密合且隨塗裝變體正確切換。
  - 在物理軌道與天空照明下校準表面（尖銳定向太陽光主鍵光配 Earthshine 地球反照／天空半球補光），避免平坦灰室均勻補光掩蓋接縫陰影與粗糙度對比。
- **強制多尺度視覺驗收門檻**：
  - 視角組除整體 3/4 視角與正交三視圖外，必須強制納入微距特寫鏡頭（如 `scm_closeup`、對接鎖扣／捕獲環、機械臂腕部與檢修門鉸鏈、座艙儀表角隅），在近景下檢查倒角、扣件穿插與貼圖解析度。
  - 驗收分兩段進行：先於**中性灰模（neutral clay shading）**下確認幾何剪影、倒角與結構貼合；再切回完整 PBR 材質與**刺眼定向日光**檢查鏡面高光滾降、反照率動態範圍與遮蔽陰影，兩段各自通過始可視為視覺驗收完成。
- **相鄰蒙皮的接縫必須點對點**：兩片蒙皮沿同一曲線相接、分段卻不同時，頂點之間會裂開數公釐的縫，遠看成為沿縫的虛線或閃爍黑點，近看才知道是透光。優先讓兩側共用同一組分段（例如整個機翼共用含鉸鏈線的弦向分段）；窗孔旁等無法共用處，用 `vehicles/wp3d/src/mesh/stitch.rs` 在彼此的頂點處切開邊緣。切開後兩側法線須在接縫處平均成同一方向（`blend_joints`），否則亮度沿縫呈階梯或鋸齒；補縫後務必放大看一張有斜光的圖。鈍後緣、翼尖頂面與操縱面兩端也要封口。測試逐邊檢查：只屬於一個三角形的邊旁不得有別的頂點。
- **布料與花紋的間距和方向用頻譜量**：取照片與同相機渲染圖的同一塊布料，各做二維傅立葉轉換，比較主峰的週期與角度，再由渲染圖的已知間距換算成公尺；目測容易把間距和方向都弄錯。紋路沿墊面自身的 `u`、`v` 走，不用零件座標平面，否則轉過邊緣就會拉長變形。

---

## 8. 提交前門檻與已知陷阱

```sh
./scripts/ci.sh
```
依倉庫規則執行完整 CI；此腳本是閘門與順序的權威來源。另執行適用的模型重建、匯出後量測及目視驗證。任一必需閘門失敗都要交代實際錯誤，不能以文件修改或局部模型檢查通過宣稱整體 CI 通過。

陷阱：
- **`cargo fmt --all`** 會連同以路徑依賴的兄弟 repo 一起格式化，改到別人的工作區。
- **每個 worktree 用自己的 `CARGO_TARGET_DIR`**：共用 target 時同名 crate 互相覆寫且仍顯示 Fresh，測試與截圖會跑到別的 worktree 的程式；建置前 `df -h ~`，完成後在自己的 target `cargo clean`。
- **版本控制只處理自己擁有的變更**：遵循適用的版本控制工具流程，不在共用 checkout 重設他人的分支或未提交工作。兄弟 repo 漂移時核對正式依賴 pin，不以暫存快照或路徑覆寫繞過建置。
- **jsbsim-rs 活塞發動機在同一模型第二次 `run_ic` 後不會重新運轉**（`propulsion/set-running` 不生效）；試飛工具因此每點重新載入模型。
- **生成時的槳距**：`EngineStartMode::Running` 跑 JSBSim 的發動機穩態求解，不執行 FCS；FCS 調速器的機型必須保留內建調速器，否則停機坪上以細距起步並自行滑走。
- **JSBSim 配平**（`do_trim(Full)`）在 FCS 驅動槳角的機型上不收斂，且增壓調壓器的平坦區使油門軸導數為零。配平失敗不破壞狀態；需要穩定飛行的測試改用短時間閉環穩定。
- **JSBSim 把全富油（φ 1.3）當最佳功率混合比**，且燃油流量 = 指示功率 × `bsfc`；全富油爬升與油耗須照手冊程序飛並對照，不能直接讀。
- JSBSim 正方向舵使機首向左、正前輪轉向使機首向右；踏板到前輪的連桿增益為 −1。
- 這台機器的 `cp` 是互動式別名；腳本中覆寫檔案用 `\cp -f`。
