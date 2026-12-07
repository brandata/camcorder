# Installing Camcorder

Camcorder copies videos off a camcorder, adds the date and time in the
corner like the camera used to, and keeps everything organised by day.

## 1. Download

Open the **Releases** page (link from whoever sent you this) and, under the
newest version, download the file for your computer:

| Computer | File |
|---|---|
| Windows | `Camcorder_…_x64-setup.exe` |
| Mac with Apple chip (M1 or newer) | `Camcorder_…_aarch64.dmg` |
| Older Intel Mac | `Camcorder_…_x64.dmg` |
| Linux | `Camcorder_…_amd64.AppImage` |

Not sure which Mac you have? Apple menu → **About This Mac**: "Chip: Apple M…"
means Apple chip; "Processor: Intel" means Intel.

## 2. Install

**Windows:** run the setup file. If a blue "Windows protected your PC" box
appears, click **More info**, then **Run anyway**. (The app isn't signed with a
paid certificate; that's all this warning means.)

**Mac:** open the `.dmg` and drag Camcorder into **Applications**. The first
time you open it, macOS will refuse because the app isn't from the App Store.
Go to **System Settings → Privacy & Security**, scroll down, and click
**Open Anyway** next to the Camcorder message. If macOS instead says the app
"is damaged", open **Terminal** and run this once, then open the app again:

    xattr -cr /Applications/Camcorder.app

**Linux:** make the AppImage executable (right-click → Properties →
Permissions, or `chmod +x Camcorder_*.AppImage`) and double-click it.

## 3. Use it

1. Connect the camcorder with its USB cable and turn it on. If the camera
   asks, choose **PC** or **USB** mode.
2. Open Camcorder. It finds the camera by itself and shows how many new
   clips there are. Click **Import**.
3. Your videos appear under **Videos**, stamped and sorted by day, in the
   **Videos/Camcorder** folder in your home folder (you can change that in
   **Settings**).

**Back up:** in **Settings → Backup**, choose a folder on an external drive.
From then on, whenever that drive is plugged in, the app offers to copy
anything new onto it.

## Updates

The app checks for a new version when it starts and shows a bar at the top
when one is ready. Click **Install update**; it restarts by itself.
