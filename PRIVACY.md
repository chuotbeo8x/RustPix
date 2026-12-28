# Privacy

RustPix processes images on your device. It never uploads your images, metadata or settings, and it has no telemetry, analytics, crash reporting or ads.

## When RustPix uses the network

RustPix connects to the internet only when you ask it to:

| What you do | Where it connects |
| ----------- | ----------------- |
| Press **Check for updates** in Settings | `api.github.com` |
| Download the background removal model in AI Studio | `github.com` |
| Download the upscaling model in AI Studio | `huggingface.co` |

These sites see your IP address, as with any download. RustPix sends them no images or settings. Once a model is downloaded, AI Studio works offline.

The optional **Local HTTP API** is off by default. When you turn it on, it accepts connections from your own computer only, unless you start it from the command line with `--allow-lan`.

## What RustPix stores

Settings, usage totals and AI models stay in the folder that contains `RustPix.exe`. Delete that folder to remove them. Windows WebView2, which draws the app window, also keeps its own cache and a few display preferences in `%LOCALAPPDATA%\com.rustpix.app`. If you added RustPix to the Windows Explorer menu, turn that off in Settings first.

## Questions

Open an [issue](https://github.com/chuotbeo8x/RustPix/issues), or use the private contact in [SECURITY.md](SECURITY.md).
