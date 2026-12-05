# Logitech MX Master 4

| Feature | Periphon or desktop behavior |
| --- | --- |
| Darkfield optical sensor | Periphon reads the mouse’s DPI range and step. The tested mouse reported 200–8,000 DPI in increments of 50. |
| MagSpeed wheel and SmartShift | Read and change wheel mode, adaptive sensitivity, ratchet force, high-resolution scrolling and scroll direction. |
| Horizontal thumb wheel | Horizontal input works through Linux. Periphon can reverse its direction. |
| Eight buttons and Haptic Sense Panel | The primary clicks keep their desktop functions. Periphon offers firmware-supported auxiliary button assignments and listens for the thumb panel while running. |
| Actions Ring | Up to eight app icons surround the pointer. Tap the thumb panel and click an icon, or hold the panel, hover an icon and release. The center menu lets you add, replace or remove apps. |
| Haptic feedback | Entering a new action bubble plays one pulse. Choose the waveform or turn feedback off. Periphon stores the choice on this computer and sends the selected pattern to the mouse. |
| Bluetooth LE, Logi Bolt and Easy-Switch | Linux handles Bluetooth pairing. Periphon detects responding devices after a host switch. The hardware button supports up to three paired hosts. Periphon’s ring and haptic feedback were tested on Bolt, and DPI write and readback were tested over direct Bluetooth. |
| Power and physical design | Battery reporting, USB-C charging, quiet clicks and tracking on glass. Logitech rates battery life up to 70 days, depending on usage. |
| Options+ software services | Flow between computers, automatic per-app profiles, Smart Actions, marketplace plug-ins, app-specific haptic events and firmware updates are outside the current implementation. |

Logitech documents the sensor, wheels, buttons and connectivity in its [specifications](https://hub.sync.logitech.com/mx-master-4/post/specifications---mx-master-4-56yxP4pGopsEsxB) and [datasheet](https://www.logitech.com/content/dam/logitech/en/business/pdf/mx-master-4-business-datasheet.pdf). Its [product page](https://www.logitech.com/en-us/shop/p/mx-master-4) describes the vendor software integrations. The first-party HID++ implementation uses [Logitech’s protocol documentation](https://github.com/Logitech/cpg-docs) and published [on-device haptic measurements](https://github.com/renangraciano/logi-tune-linux/blob/main/docs/haptic-waveforms.md).

<img src="images/actions-ring.png" alt="Periphon Actions Ring with four configurable applications" width="270">

Logitech describes feedback on navigation and on activation in its [haptic feedback guide](https://hub.sync.logitech.com/mx-master-4/post/haptic-feedback-guide-fgAEJmLZXL9iQXK). Periphon uses one software pulse on hover.
