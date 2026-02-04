# 项目代号：Oh-Voice (Rust + Tauri)

## 1. 产品定义 (Product Definition)

### 核心功能

一个基于桌面的全局语音输入工具。用户按下快捷键说话，松开后，软件将语音转换为经过润色的文本，并自动粘贴到当前光标所在位置。

### MVP 边界 (Scope)

* **输入**：仅支持全局热键（如长按 `F1` 或 `Option`）触发录音。
* **输出**：通过系统剪贴板 + 模拟 `Ctrl+V` (Windows) / `Cmd+V` (macOS) 上屏。
* **处理模式**：非流式（Batch Processing）。录音结束后一次性上传处理。
* **UI**：仅包含一个托盘图标（Tray）和一个居中的极简状态悬浮窗（HUD）。
* **设置**：支持用户填入自己的 API Key（OpenAI 格式）。

---

## 2. 交互流程设计 (User Flow)

1. **Idle (待机)**：程序后台静默运行，系统托盘显示图标。
2. **Trigger (触发)**：
* 用户**按住**快捷键（例如 `option`）。
* 屏幕中央出现一个小的半透明悬浮窗，有一定波动效果，能表达正在倾听的状态。
* 程序开始录制麦克风音频。


3. **Process (处理)**：
* 用户**松开**快捷键。
* 悬浮窗状态变为显示转圈动画，能体现“思考中... (Thinking)”，。
* 后台异步执行：`Audio -> ASR -> LLM`。


4. **Injection (注入)**：
* 后台获取最终文本。
* 写入剪贴板。
* 模拟粘贴快捷键。
* 悬浮窗显示能表达完成状态的动画并淡出消失。


5. **Error (异常)**：
* 如果 API 请求失败，悬浮窗变红显示错误信息，用户点击后消失。



---

## 3. 技术架构 (Technical Architecture)

### 技术栈

* **Core**: Rust
* **GUI / App Framework**: Tauri v2 (推荐) 或 v1
* **Frontend (HUD)**: HTML/CSS/JS (极简，无复杂框架，保证启动速度)
* **Audio**: `cpal` (录制), `hound` (WAV 编码)
* **Input/Clipboard**: `arboard` (剪贴板), `enigo` (模拟键盘), `tauri-plugin-global-shortcut` (快捷键)
* **Network**: `reqwest` (HTTP Client)

### 模块划分 (Modules)

#### A. State Manager (Rust)

管理应用的核心状态，防止状态冲突（例如在处理时按键无效）。

```rust
enum AppState {
    Idle,
    Recording,
    Processing,
    Pasting
}

```

#### B. Audio Recorder (Rust)

* 负责调用 `cpal` 获取默认麦克风输入流。
* 将 PCM 数据流暂存为内存中的 `Vec<f32>` 或临时 `.wav` 文件。
* **关键点**：需要处理静音检测（VAD）吗？MVP阶段**不需要**，完全依赖按键时长。

#### C. API Client (Rust)

封装 HTTP 请求。需要两个核心函数：

1. `transcribe_audio(audio_data) -> String`: 调用 ASR API (如 Whisper/SenseVoice)。
2. `refine_text(raw_text, prompt) -> String`: 调用 LLM API (如 DeepSeek)。

#### D. System Interaction (Rust)

1. **Hotkey**: 监听键盘按下和抬起事件。
2. **Injector**:
* `backup_clipboard()`: (可选，MVP可先不做) 保存用户原有剪贴板。
* `set_clipboard(text)`: 写入 AI 文本。
* `trigger_paste()`: 发送 `Ctrl+V`。



---

## 4. 数据接口定义 (Data Structures)

### 配置文件 (config.json)

这是用户需要填写的内容，MVP 阶段可以直接用 JSON 文件存储。

```json
{
  "asr_api_url": "https://api.example.com/v1/audio/transcriptions",
  "asr_api_key": "sk-xxxxxx",
  "llm_api_url": "https://api.deepseek.com/v1/chat/completions",
  "llm_api_key": "sk-xxxxxx",
  "llm_model": "deepseek-chat",
  "system_prompt": "你是一个语音输入助手。请将用户的语音转录内容进行修正。去除口语中的废话（如嗯、啊、那个），修正逻辑错误，添加正确的标点符号。直接输出修正后的文本，不要包含任何解释。"
}

```

### LLM Prompt 策略

这是你提到的“不同角色”的基础。MVP 阶段我们只硬编码一个 Default Role。

* **Input**: "那个，周五下午三点，我们开个会吧，哦不对，改到周四。"
* **Prompt**: (见上文 system_prompt)
* **Output**: "我们周四下午三点开个会吧。"

---

## 5. 开发路线图 (Implementation Roadmap)

让 AI 帮你写代码时，建议按这个顺序提问：

1. **Step 1: 搭建骨架**
* *Prompt*: "使用 Tauri v2 和 Rust 创建一个项目。实现一个系统托盘，和一个默认隐藏的透明窗口（HUD）。写一个全局快捷键 option，按下时显示窗口，松开时隐藏。"


2. **Step 2: 录音实现**
* *Prompt*: "在 Rust 后端实现录音功能。使用 `cpal` 库。按下 F1 开始录制并存入内存 Buffer，松开 F1 停止录制并将数据保存为临时 wav 文件。"


3. **Step 3: API 对接**
* *Prompt*: "使用 `reqwest` 实现一个异步函数，读取 wav 文件并发送给 OpenAI 格式的 Whisper 接口（或阿里 SenseVoice），获取返回的 text。"


4. **Step 4: 剪贴板注入**
* *Prompt*: "实现一个 Rust 函数，使用 `arboard` 将文本写入剪贴板，然后使用 `enigo` 模拟按下 Ctrl+V (或 Cmd+V)。请注意处理跨平台差异。"


5. **Step 5: 串联**
* *Prompt*: "将上述步骤串联起来：按键 -> 录音 -> API转写 -> API润色 -> 粘贴 -> 隐藏窗口。"


---
