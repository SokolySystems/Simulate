---
name: vehicle-photo-fit
description: Fit and verify Simulate vehicle geometry and materials against drawings and coincident photographs, including cockpit and exterior views, camera calibration and render checks.
---

# 圖紙與同機位照片

從[載具入口](../../skills.md)的 §1、§3 和 §7.3 確認構型、座標及交接要求。172S 的圖層所有權與重建命令見[模型手冊](../../c172s/design/visual.md#rebuild-and-inspect-a-change)。

1. 先按序號篩選工程圖與零件目錄。另列現機照片能確認的改裝。量測值、從圖上讀出的比例、照片擬合及展示假設分欄記錄。看不清銘牌時保留替代件假說及對應殘差。
2. 原片就地讀取。記錄方向、實際長寬、主點、焦距、畸變與像素原點。分開定姿點、擬合特徵和保留視角。攝影機先用機身固定點解算，之後固定相機比較新舊網格。軸心、活門、舵面不能同時當作相機基準與被測量。
3. 先用工程圖固定尺寸，再由不同方向的照片解深度。把同一部件的軸心、軸向、單位與旋轉順序傳給可見層和檢修層。螺旋槳的安裝傾角、停放相位與曲軸相位分開。核對輪轂、葉根、動態槳盤及進氣口齒圈使用同一旋轉軸。
4. 每張輸出都回投至原片的像素格。先看輪廓和 50% 疊圖，再看局部邊緣。逐圖列出點數、RMS、最大誤差、遮擋和保留視角的退步。失焦區只比較中心及可見範圍。不要用局部拉伸或重調焦距掩蓋誤差。
5. 重開兩個尾號的頂層 USD。除了點位，還檢查孔邊、接縫、最小間隙和動件掃過的空間。針對齒圈或皮帶輪，用軸向截面裁切三角形，包含跨界邊的最近點。分開報告連續包絡與離散姿態。
6. 幾何固定後，在相同曝光、日照、濕度與視角下比對材質。乾、濕各留一組，檢查雨珠在運動時是否黏在表面，漆面和玻璃反光是否穿過座艙。烘焙表與實際繪製順序同版，換幾何後驗證兩個尾號。

## 172S 原生相機

從 Simulate 根目錄執行。設定 `CAMERAS` 為本機相機 JSON 的絕對路徑，`OUT` 為空輸出目錄。測候選包另設 `SIMULATE_C172_PACKAGE` 指向包根，測內建版時取消該變數。

```sh
SIMULATE_C172_SURVEY="$CAMERAS" SIMULATE_VERIFY_OUT="$OUT" \
SIMULATE_C172_TAIL=n642sp SIMULATE_C172_SURVEY_SCALE=2 \
SIMULATE_C172_SURVEY_RAMP=1 SIMULATE_C172_SURVEY_WATER=0 \
cargo test --locked -p simulate-app --lib render_c172_survey -- --ignored --nocapture
```

[相機實作](../../../apps/simulate-app/src/cockpit_rig/verify_shots/fidelity_audit/c172s/survey.rs)讀取以英數字或底線命名的視角。每筆含機體模型公尺座標 `eye`、依次為右下前的正交單位軸 `axes`、像素焦距 `f`、寬高 `size`。外部設 `exterior`，操縱量用 `yoke` 和 `pitch_trim`。出圖帶留邊，短邊涵蓋原視野的 1.08 倍。直幅先轉回相機方向，再依主點和鏡頭模型重投影。額外的主點和畸變參數不會在此測試自動套用。

交付可分享的座標、檢查工具、相機及資產雜湊。原片、個資、含原片的疊圖和未授權手冊保留在受控範圍。記錄實際跑過的機位與二進位版本，分開判定照片吻合、幾何通過和飛行模型驗收。
