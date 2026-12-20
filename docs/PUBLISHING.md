# Publish Maccy for Windows to Microsoft Store

Version **3.0.3.0** is a native x64 MSIX for Windows 11 desktop, version 22H2 or later. Store customers receive a Microsoft-signed installation and updates through the Store. [Microsoft’s signing guide](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)

For an update to [the existing listing](https://apps.microsoft.com/detail/9n862vr5mks2), open [Maccy in Partner Center](https://partner.microsoft.com/dashboard/products/9N862VR5MKS2/overview) and skip registration. Keep the existing identity, price, markets and listing assets. Check for an existing submission before creating another one. The 2.9.1 package was architecture-neutral. Review device coverage before submitting the x64 update.

## 1. Register and reserve the product name

1. Sign in with the Microsoft account you want to use as publisher. Choose **Individual** if publishing in your own name. The individual registration flow is free in supported markets. Complete Microsoft’s identity verification and accept the developer agreement. [Start registration](https://storedeveloper.microsoft.com/) · [Individual registration guide](https://learn.microsoft.com/en-us/windows/apps/publish/whats-new-individual-developer)
2. In **Partner Center → Apps and games → New product**, choose the **MSIX or PWA app** option. The intended Store title is **Maccy for Windows (Unofficial)**. Check availability and your rights to use the name and artwork before reserving it. Use your own publisher name. [Partner Center](https://partner.microsoft.com/dashboard/apps-and-games/overview)
3. Keep the **exact reserved display name**. In the product sidebar, open **Product management → Product identity** and copy **Package/Identity/Name**, **Package/Identity/Publisher** (the entire `CN=…` value), and **Package/Properties/PublisherDisplayName**. These three values and the reserved name are public identifiers and are all the build needs from your account. [Where to find the identity values](https://learn.microsoft.com/en-us/windows/apps/publish/view-app-identity-details)

## 2. Build the upload file

From the repository root, use PowerShell 7 with the [native build prerequisites](BUILDING.md#build-and-run). Run the following block and paste the value shown for each field in Partner Center when prompted. The reserved product name is set on the last line.

```powershell
$identityName = Read-Host 'Package/Identity/Name'
$publisher = Read-Host 'Package/Identity/Publisher (including CN=)'
$publisherDisplayName = Read-Host 'Package/Properties/PublisherDisplayName'
pwsh ./rust/package.ps1 `
  -IdentityName $identityName `
  -Publisher $publisher `
  -PublisherDisplayName $publisherDisplayName `
  -DisplayName 'Maccy for Windows (Unofficial)'
```

Upload **`rust/dist/Maccy-Store_3.0.3.0_x64.msix`**. The build compiles both executables, includes the upstream MIT license, third-party notices and offline privacy policy, and validates the package using MakeAppx. The file is unsigned at this stage. Microsoft signs it after it passes certification. The `LocalTest` package uses a separate identity for development. [Accepted packages and signing](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)

## 3. Test the submission build

On a Windows test account with Developer Mode enabled, use a Windows SDK developer shell with `MakeAppx.exe` on PATH. Use a fresh layout directory and keep it in place while the test app is registered. To rehearse before reserving the name, run the build with `-LocalTest` and substitute the `Maccy-LocalTest` file below.

```powershell
$package = Resolve-Path './rust/dist/Maccy-Store_3.0.3.0_x64.msix'
$layout = Join-Path $env:TEMP ('Maccy-layout-' + [guid]::NewGuid())
MakeAppx.exe unpack /p $package /d $layout
if ($LASTEXITCODE) { throw 'MSIX unpack failed.' }
Add-AppxPackage -Register (Join-Path $layout 'AppxManifest.xml')
```

1. Start the app from Start. Copy two sample lines separately in Notepad. Press **Ctrl+Shift+C**, search for the first line and use **Alt+Enter** to paste it at the cursor. If another clipboard app uses the shortcut, click Maccy’s notification-area icon and change the opening shortcut in Preferences.
2. Check **Preferences → General → Manage startup in Windows**, **Privacy → Privacy policy (English)** and **Updates**. The Store edition keeps its own history and preferences. A user switching from the portable edition starts with an empty history.
3. Run **Windows App Certification Kit** as administrator, choose **Validate a Store app**, select the installed submission build and review its report. Perform a clean installation check through a private Store audience or package flight if you want to verify Microsoft-signed installation and updates before a public rollout. [Windows App Certification Kit](https://learn.microsoft.com/en-us/windows/uwp/debug-test-perf/windows-app-certification-kit) · [Store readiness checklist](https://learn.microsoft.com/en-us/windows/apps/publish/store-readiness-checklist)

After testing, quit the test app. To remove the development registration and its test history, run this in the same PowerShell session.

```powershell
$testPackage = Get-AppxPackage | Where-Object InstallLocation -eq $layout
if ($testPackage) { Remove-AppxPackage -Package $testPackage.PackageFullName }
```

## 4. Complete the Partner Center submission

In the product overview, select **Start your submission**. Complete the sections shown in Partner Center. [Microsoft’s submission walkthrough](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/create-app-submission)

| Section | What to enter |
| --- | --- |
| Pricing and availability | Select the markets, price and release timing you want. Choose **Free** if you want to match the GitHub release. Select manual publishing if you want to choose when the certified app goes live. |
| Properties and age ratings | Choose the desktop utility category that fits. Complete the age-rating questionnaire. Disclose that the app accesses potentially personal data on the clipboard, processes it locally and saves it under the Windows user account. |
| Privacy and support | Review [the privacy policy](../Store/Listing/Privacy.txt) and publish the same text at a stable HTTPS URL you control, for example on your project’s GitHub Pages site. Open it signed out and paste the URL into Partner Center. Supply a monitored support email or website in the public listing so the policy’s contact instructions lead somewhere. Review the in-app and hosted copies together when changing the policy. [Privacy and support fields](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/support-info) |
| Packages | Upload the `Maccy-Store` file from step 2 and wait for Partner Center to validate its identity, version and device family. |
| Store listings | Add [the desktop screenshot](../Store/Listing/Clipboard-history.png) and the English and French listing text. For the English trailer, extract [Maccy-Demo.zip](../Store/Listing/Maccy-Demo.zip), upload the MP4 and [its thumbnail](../Store/Listing/Demo-thumbnail.png), and enter **Search, pin and personalize your clipboard history** as the title. Both images and the video are 1920 × 1080. [Microsoft’s asset requirements](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images) |
| Submission options | Add the full-trust explanation and reviewer instructions below. Review the submission, then choose **Submit to the Store**. Monitor certification in Partner Center and publish the approved submission according to your selected release timing. |

**Suggested listing description**

> Search your clipboard history with Ctrl+Shift+C. Find earlier copies of text, images and files, pin the items you reuse, and paste several items in sequence. Match your Windows theme or choose Light, Dark, Sage or Plum. Search for words inside copied images using Windows’ on-device text recognition. History is encrypted for your Windows account. This is an independently maintained, unofficial Windows port of Maccy.

**Restricted capability justification for `runFullTrust`**

> Maccy is a native Rust desktop clipboard manager. It listens for Win32 clipboard changes while running in the notification area, registers a user-configurable global shortcut, restores native clipboard formats, and pastes into the previously focused desktop application at the user’s request. It runs with the signed-in user’s privileges. History is encrypted locally and image text recognition runs on the device.

**Notes for certification**

> Launch Maccy from Start. Its notification-area icon appears. Copy two different sample lines in Notepad. With Notepad focused, press Ctrl+Shift+C or click the tray icon. Search for the first line and press Alt+Enter to paste it into Notepad. Right-click the tray icon for Preferences and Quit. No account is needed. Windows Settings controls startup at sign-in.

## Future updates

Keep the same Partner Center product and package identity. Increase the version in [Cargo.toml](../rust/Cargo.toml) and refresh the lockfile. The packaging script adds a fourth component of zero. Rebuild and create a new submission under the same product. After approval, Store customers receive updates through Microsoft Store. [Store package numbering](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/app-package-requirements)
