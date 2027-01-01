---
name: vehicle-systems
description: Trace and test vehicle MBD signals, electrical buses, actuators, sensor feedback and flight model interfaces in Simulate, especially flap, trim and switch faults.
---

# MBD 系統與指示

先從[載具入口](../../skills.md) §1 與 §5 選定構型和指示契約。改動哪個系統就讀相應的小節。涉及實物連桿及檢視器時，再用[檢修與可見層](../vehicle-inspection/SKILL.md)。

## 共用邊界

- 記下圖號、修訂、適用序號、電源端、回路、機械輸出、感測位置、單位和正負號。把指令、供能、實際運動、讀值、故障及顯示逐項對到一個權威狀態。檢查停機、通電、失電、重新上電和重播。
- 在安裝時按名稱與單位綁定訊號。每個模擬 tick 讀同一份已完成樣本。讀取缺漏、非有限值、未裝該系統和實測零值要能區分。面板與檢修視圖只讀狀態。使用簡化機型時另測回退行為，避免把推算當成量測。
- 在 [172S 轉接層](../../../apps/simulate-app/src/flight/plant_block/fitted)核對實際名稱。改信號時同步檢查核心姿態、機型綁定、互動命中、USD 動件及故障回放。外觀分左右不代表飛行模型已計算非對稱氣動。

## 襟翼與機械隨動

沿 WDM 27-50-01 核對選位開關、兩條馬達線、常閉接點、限位和接地。以兩端電位差判方向，另檢查斷路器及斷線。保持手柄指令、馬達運動、鋼纜回授指針與左右翼面獨立。172S 對應 `flap.handle`、`flap.angle`、`flap.left`、`flap.right`，單位均為 rad。

測 0、10、20、30 度、兩檔之間、壓過末檔保持、收回、半途反轉、單側卡滯和失電。至少一例讓手柄、指針及兩翼不同。同時核對供電、軸向行程及兩端實際角度。記下哪一段由控制律或 FDM 近似。

## 配平與伺服

區分輪軸的累積轉角、指針行程、尾翼片偏角。172S 的 `trim.wheel_angle`、`trim.indicator` 和 `trim.pitch` 都以 rad 傳送，在轉接層按上下不同止點轉成顯示方向。試多圈、反轉空程、到止點、指示拉索卡住、單半開關、兩半一致、斷電及伺服中斷。先確定裝機設備與適用手冊，再套用 AP 解除或電動配平互鎖。缺少型號補篇時明列速率假設。

## 匯流排與電器

沿 WDM 第 24 章追查每條支路的電源、接觸器、跨接、保護及回流。記錄開關機械位置、觸點、供電電壓、負載輸出及告警取樣點。分別切斷上游電源、支路保護、接地與個別燈具，驗證另一匯流排和獨立負載仍依圖動作。檢查復歸及故障保持。相似標籤如發動機儀表和電子點火要按線號辨識。

## 分層測試

在 Simulate 根目錄執行適用的測試。檢查每次實際執行數，避免篩選為零。另在有系統實作的環境跑台架和連接實際飛行模型的場景，使用同一組指令及失效順序，比對時間戳和每步訊號。

```sh
cargo test --locked -p sim-core --lib
cargo test --locked -p sim-cockpit-3d --lib
cargo test --locked -p simulate-app --lib flight::plant_block::fitted
cargo test --locked -p sim-maplibre --lib usd_aircraft::tests::c172s
```

交接時各自說明訊號契約、系統台架、整機連動與目視確認的範圍。單一插值表通過不能代替電路或機械閉環。
