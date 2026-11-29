# SubCast 1.0.0 App Store Release Checklist & Metadata

Reference alongside [`docs/testflight-review.md`](./testflight-review.md).

## Pricing & Availability

- **Territories**: All territories **except China Mainland (中国大陆)** (no ICP filing required; avoids domestic generative-AI / podcast licensing rules).
- **Pricing model**: Paid upfront, one-time purchase (**no subscription, no IAP, no ads**).
  - Recommended launch price: **$4.99** or **$6.99** early-bird for the first 2–4 weeks, then raise to **$9.99**.
  - Or **$9.99** directly if targeting existing readers and desktop users first.

## App Store Connect Metadata

### 简体中文 (`zh-Hans`)

- **名称 (Name)**: `SubCast - 声渡双语播客`
- **副标题 (Subtitle, ≤30 chars)**: `海外播客双语字幕与AI精读`
- **宣传文本 (Promotional Text, ≤170 chars)**:
  `一次性买断，无订阅无广告。订阅海外播客与 YouTube 频道，开箱即享官方双语字幕、精选长文精读、离线缓存与金句海报；AI 问答与云端识别支持自带 API Key，数据仅存本地。`
- **关键词 (Keywords, ≤100 chars)**: `播客,双语字幕,英语学习,YouTube,精读,AI问答,Podcast,离线收听,金句海报,RSS`
- **描述 (Description)**:

```text
SubCast（声渡）是一款专注于海外播客与知识视频的双语字幕播放器。一次性买断，无订阅、无内购、无广告、无任何追踪 SDK。

【开箱即用，无需账号与 API Key】
• 订阅任意播客：支持 RSS、Apple Podcasts 链接、小宇宙及 OPML 导入
• 精选「乔木精读」：内置精选播客的中文长文精读、原文稿与豆包朗读，支持划线与跟读
• 双语字幕对照：支持双语、只看中文、只看原文三种视图，点击任意一句字幕立即跳转播放
• 自由选词交互：长按或划选正文与字幕，一键带出处复制、翻译、生成高颜值金句海报或发起提问
• 专业播放体验：后台播放、锁屏控制、章节跳转、倍速调节、离线音频缓存、收听统计与 iCloud / WebDAV 同步
• YouTube 频道订阅：内嵌官方 YouTube 播放器，支持横屏全屏双语字幕

【可选 BYOK（自带 API Key）AI 能力】
在「设置」中填入你自己的 API Key（支持 DeepSeek、OpenAI、Gemini、Claude、豆包、硅基流动等），即可按需解锁：
• 云端语音转文字（针对无官方字幕的播客单集）
• 一键生成中文 AI 导读与长文精读
• 针对单集全文自由提问，回答附带可点击跳转的精确时间戳

【隐私边界】
你的订阅、收听进度、笔记与 API Key 均只保存在本机与系统钥匙串中。App Store 版本默认关闭匿名共享字幕上传，可在「设置 › 通用」中自主决定是否开启。
```

### English (`en-US`)

- **Name**: `SubCast: Bilingual Podcast`
- **Subtitle (≤30 chars)**: `Bilingual Captions & AI Reader`
- **Promotional Text (≤170 chars)**:
  `One-time purchase—no subscriptions, no ads. Follow podcasts & YouTube with bilingual subtitles, curated deep-read articles, offline listening, and optional BYOK AI Q&A.`
- **Keywords (≤100 chars)**: `podcast,bilingual,subtitles,transcript,language learning,RSS,AI summary,deep read,audio,notes`
- **Description**:

```text
SubCast is a focused podcast and video player built for bilingual listening and deep reading. One-time purchase—no subscriptions, no in-app purchases, no ads, and no tracking SDKs.

WORKS OUT OF THE BOX (NO ACCOUNT OR API KEY NEEDED)
• Subscribe anywhere: RSS feeds, Apple Podcasts links, OPML import, and YouTube channels (played via YouTube's official embedded player)
• Bilingual subtitles: Switch between Bilingual, Chinese-only, and Original views; tap any line to jump straight to that moment
• Curated Deep Reads: Structured Chinese long-form articles and transcripts with read-along highlighting
• Select & capture: Highlight text to copy with citation, translate inline, save quote cards, or generate shareable posters
• Podcast essentials: Background audio, lock-screen controls, chapters, variable playback speed, offline podcast downloads, listening stats, and iCloud / WebDAV sync

OPTIONAL AI FEATURES (BRING YOUR OWN KEY)
Add your own API key (DeepSeek, OpenAI, Gemini, Claude, Groq, Doubao, SiliconFlow, and more) in Settings to unlock:
• Cloud speech-to-text for podcast episodes without captions
• One-tap AI episode guides and full-length readable articles
• Episode Q&A with clickable timestamps that jump back to the exact quote

PRIVACY BY DESIGN
No account required. Subscriptions, progress, notes, and API keys stay on your device and iOS Keychain. Anonymous shared-transcript uploading is off by default in the App Store edition (opt-in under Settings › General).
```

## App Privacy Questionnaire (`App Store Connect`)

- Matches [`PrivacyInfo.xcprivacy`](../src-tauri/gen/apple/subcast-mobile_iOS/PrivacyInfo.xcprivacy) and [`PRIVACY.md`](../PRIVACY.md):
  - **Data Used to Track You**: None (`NSPrivacyTracking = false`)
  - **Data Linked to You**: None (no accounts)
  - **Data Not Linked to You**: If Apple asks about optional opt-in shared subtitles/guides or error diagnostics, declare `Other User Content` / `Product Interaction` only as needed, or keep `Data Not Collected` if strictly opt-in user-initiated public text sharing (review Apple's current App Privacy form before submitting).

## App Review Information

- **Sign-in required**: No
- **Review Notes**: Reuse the reviewer tour and Guideline 5.2.3 notes from [`docs/testflight-review.md`](./testflight-review.md), and additionally note:
  - `SubCast` is a paid-upfront app with no IAP/subscriptions and no external payment links or donation QR codes in the App Store build.
  - All core features (RSS subscription, playback, chapters, offline podcast audio, subtitles, curated deep reads, poster export, stats) work immediately with zero API keys configured.
