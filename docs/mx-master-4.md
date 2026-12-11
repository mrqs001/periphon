# Logitech MX Master 4

| Feature | Periphon or desktop behavior |
| --- | --- |
| Darkfield optical sensor | Periphon reads the mouse’s DPI range and step. The tested mouse reported 200–8,000 DPI in increments of 50. |
| MagSpeed wheel and SmartShift | Read and change wheel mode, adaptive sensitivity, ratchet force, high-resolution scrolling and scroll direction. |
| Horizontal thumb wheel | Horizontal input works through Linux. Periphon can reverse its direction. |
| Eight buttons and Haptic Sense Panel | The primary clicks keep their desktop functions. Periphon offers firmware-supported auxiliary button assignments and listens for the thumb panel while running. |
| Actions Ring | Up to eight actions surround the pointer. Tap the thumb panel and click an icon, or hold the panel, hover an icon and release. Hover to see the action name and shortcut in the center. Click **Edit ring** in the center to configure app launches, keyboard shortcuts and region captures. |
| Haptic feedback | Entering a new action bubble plays one pulse. Choose the waveform or turn feedback off. Periphon stores the choice on this computer and sends the selected pattern to the mouse. |
| Bluetooth LE, Logi Bolt and Easy-Switch | Linux handles Bluetooth pairing. Periphon detects responding devices after a host switch. The hardware button supports up to three paired hosts. Periphon’s ring and haptic feedback were tested on Bolt, and DPI write and readback were tested over direct Bluetooth. |
| Power and physical design | Battery reporting, USB-C charging, quiet clicks and tracking on glass. Logitech rates battery life up to 70 days, depending on usage. |
| Options+ software services | Flow between computers, Smart Actions, marketplace plug-ins, app-specific haptic events and firmware updates are outside the current implementation. |

Logitech documents the sensor, wheels, buttons and connectivity in its [specifications](https://hub.sync.logitech.com/mx-master-4/post/specifications---mx-master-4-56yxP4pGopsEsxB) and [datasheet](https://www.logitech.com/content/dam/logitech/en/business/pdf/mx-master-4-business-datasheet.pdf). Its [product page](https://www.logitech.com/en-us/shop/p/mx-master-4) describes the vendor software integrations. The first-party HID++ implementation uses [Logitech’s protocol documentation](https://github.com/Logitech/cpg-docs) and published [on-device haptic measurements](https://github.com/renangraciano/logi-tune-linux/blob/main/docs/haptic-waveforms.md).

## Configure the Actions Ring

Choose **MX Master 4 → Actions → Edit ring** or click the center of the ring. The **Actions** tab also contains hover feedback and button assignments. In **Profile**, choose **Default ring** to use it in every application, including after a restart. Choose **Follow active app** to resume automatic switching. You can edit a saved app profile in either mode. An app starts with the default actions. Its first edit saves a separate ring. **Remove app override** deletes the selected app’s custom ring.

Select an existing action or **+ Add action**. Choose an application, **Capture a region**, or **Keyboard shortcut**. For a shortcut, press the combination you want, such as **Ctrl+Shift+T**, then choose **Save shortcut**. You can give it a label, record it again, or press **Esc** while recording to keep the previous combination. The shortcut can include Ctrl, Shift, Alt or Super and one letter, digit, punctuation mark, function key or navigation key.

Choose **Folder…** beside **Files** or **Terminal** to set its starting directory. Click **Browse…**, select a directory, then choose **Save folder**. You can also enter an absolute path or one starting with `~/`. Clear the field to restore that application’s usual starting directory.

On KDE Plasma, opening the ring captures the foreground window’s identity. With **Follow active app** enabled, Periphon selects the matching ring. In either mode, it checks that the same window has focus before sending a shortcut. On first use, the desktop asks for keyboard access for the current session. Other desktops can use the default ring for application launches and region captures.

**Screenshot** opens Flameshot’s region picker after the ring disappears. If Flameshot is absent, Periphon looks for Spectacle, GNOME Screenshot or Xfce Screenshooter. Existing rings keep their apps and order when upgraded, and the original Screenshot entry becomes a region capture.

<img src="images/mouse-actions.png" alt="Mouse actions, feedback and button assignments" width="270">
<img src="images/actions-ring.png" alt="Periphon Actions Ring with four configurable applications" width="270">
<img src="images/action-profiles.png" alt="Default ring editor with folder controls" width="270">

Logitech describes feedback on navigation and on activation in its [haptic feedback guide](https://hub.sync.logitech.com/mx-master-4/post/haptic-feedback-guide-fgAEJmLZXL9iQXK). Periphon uses one software pulse on hover.
