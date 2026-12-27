<div align="center">

# session-janitor

**एक तेज़ और हल्का Windows 11 ट्रे ऐप जो पुराने AI कोडिंग टूल्स के सेशन और कैश को सुरक्षित रूप से ढूँढकर साफ़ करता है — ऑफ़लाइन Git पुश-स्टेटस जाँच के साथ।**

[![Release](https://img.shields.io/github/v/release/junseokandylee/session-janitor?style=flat-square&color=0078D4)](https://github.com/junseokandylee/session-janitor/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/junseokandylee/session-janitor/ci.yml?style=flat-square)](https://github.com/junseokandylee/session-janitor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-green?style=flat-square)](../../LICENSE)

[English](../../README.md) · [한국어](README.ko.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Português](README.pt-BR.md) · [Русский](README.ru.md) · **हिन्दी**

</div>

---

## session-janitor क्यों?

Claude Code, Codex CLI, ZCode, OpenCode, Gemini CLI, Cursor, Windsurf और Cline जैसे AI कोडिंग टूल्स डिस्क पर चुपचाप **कई गीगाबाइट** पुराने वर्कस्पेस, `.jsonl` लॉग और Electron कैश जमा कर देते हैं। इन्हें मैन्युअल रूप से हटाना समय लेने वाला और जोखिम भरा होता है क्योंकि अनपुश्ड Git कमिट्स खोने का खतरा रहता है।

**session-janitor** आपके Windows सिस्टम ट्रे में हल्के रूप से चलता है, **0.5 सेकंड से भी कम** समय में **18+ AI कोडिंग टूल्स** (`PATH`, Scoop, Chocolatey, Store/MSIX और पोर्टेबल इंस्टॉल सहित) को स्कैन करता है, और **बिना इंटरनेट के Git पुश स्थिति** जाँचकर सुरक्षित रूप से स्टोरेज खाली करने देता है।

---

## स्क्रीनशॉट्स

| लाइट मोड (क्लीनअप सूची) | डार्क मोड (क्लीनअप सूची) |
|---|---|
| ![लाइट मोड](../screenshots/sessions-light.png) | ![डार्क मोड](../screenshots/sessions-dark.png) |

| समर्थित टूल्स | सेटिंग्स |
|---|---|
| ![टूल्स](../screenshots/tools-light.png) | ![सेटिंग्स](../screenshots/settings-light.png) |

---

## मुख्य विशेषताएँ

- **18+ AI टूल्स + कस्टम फ़ोल्डर**: CLI एजेंट, डेस्कटॉप ऐप, AI IDE और VS Code एक्सटेंशन के साथ अपने कस्टम फ़ोल्डर और पैटर्न (`*.jsonl` आदि) जोड़ें।
- **5-स्तरीय ऑटो डिस्कवरी**: `PATH` + Scoop `.shim`, एनवायरनमेंट वेरिएबल (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `VSCODE_PORTABLE`, `XDG_*`), Windows Registry (`Uninstall`/`App Paths`), MSIX `LocalCache` और पोर्टेबल `data\user-data` से गैर-मानक इंस्टॉल भी पहचानता है।
- **ऑफ़लाइन 2-टियर Git जाँच**: बिना GitHub लॉगिन या नेटवर्क के `.git` फ़ाइलें पढ़कर (Tier 1) और `git status`/`rev-list` (Tier 2) से पुश्ड, अनपुश्ड, डाइवर्ज्ड और अनकमिटेड बदलाव दिखाता है।
- **वन-क्लिक सुरक्षित चयन**: पुश हो चुके रेपो, सुरक्षित कैश और पुराने लॉग चुनता है और अनपुश्ड प्रोजेक्ट्स को अपने आप बाहर रखता है।
- **अति-तीव्र स्कैन (~0.3 सेकंड)**: `measure_if_stale()` किसी भी हाल ही में बदली फ़ाइल के मिलते ही स्कैन रोककर सक्रिय प्रोजेक्ट्स को तुरंत छोड़ देता है।
- **सुरक्षा गारंटी**: `session_index.jsonl` या `db.sqlite` कभी नहीं हटाता, डेस्कटॉप कैश के लिए सख्त **व्हाइटलिस्ट** (`Local Storage`/`IndexedDB` सुरक्षित), सेशन पिन-प्रोटेक्शन, Recycle Bin मोड और `history.jsonl` ऑडिट लॉग।

---

## यह कैसे काम करता है

```mermaid
flowchart LR
    A["1. 5-स्तरीय खोज<br/>PATH · Env · Registry · MSIX"] --> B["2. समानांतर संग्रह<br/>फ़ोल्डर · फ़ाइलें · कैश"]
    B --> C["3. त्वरित शॉर्ट-सर्किट<br/>सक्रिय प्रोजेक्ट तुरंत छोड़ें"]
    C --> D["4. ऑफ़लाइन Git जाँच<br/>Tier 1(.git) · Tier 2(git CLI)"]
    D --> E["5. सुरक्षित सफाई<br/>GUI · Recycle Bin · Auto-Clean"]
    E --> F["6. ऑडिट लॉग<br/>history.jsonl"]
```

विस्तृत जानकारी के लिए [docs/ARCHITECTURE.md](../ARCHITECTURE.md) और [docs/USAGE.md](../USAGE.md) पढ़ें।

---

## डाउनलोड और इंस्टॉल

**[GitHub Releases](https://github.com/junseokandylee/session-janitor/releases)** से नवीनतम संस्करण डाउनलोड करें:

- **Windows इंस्टॉलर (x64 / ARM64, अनुशंसित)**: `session-janitor-v1.2.0-windows-{x64|arm64}-setup.exe` — बिना एडमिन अधिकार के डबल-क्लिक कर इंस्टॉल करें।
- **पोर्टेबल ZIP (x64 / ARM64)**: `session-janitor-v1.2.0-windows-{x64|arm64}-portable.zip` — अनज़िप करें और सीधे `session-janitor.exe` चलाएँ।
- **CLI (PowerShell)**:
```powershell
.\session-janitor.exe --scan --days 30 | Out-String
.\session-janitor.exe --scan --days 30 --json | Out-String
```

## सोर्स से बिल्ड करें

```powershell
git clone https://github.com/junseokandylee/session-janitor.git
cd session-janitor
$env:RUST_MIN_STACK = "134217728"
cargo build --release -j 1
cargo test --release -j 2
```

## लाइसेंस

[MIT License](../../LICENSE)
