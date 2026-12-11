# Acorn 0.6.0 — device test checklist

For Brian, on a phone (Android) and a Windows PC. Work through the steps in order. Tick a box only when you see what the step says to look for. If something fails, note the step number, which device, and what you saw (a short description or a screenshot is enough).

This build ships with one course already inside the app: **First Words, Level 1, Classical Latin**. The other eleven public courses are separate zip files you add yourself. The private course is not in the app and not in the public zip folder.

**Files**

- Android: `out-apk/acorn-0.6.0-debug.apk` (signed with the usual shared debug key, not a Play Store key)
- Windows: `out-desktop/acorn-0.6.0-windows-x64.zip` — unzip it, keep `Acorn.exe` and `WebView2Loader.dll` together, and have the Edge WebView2 Runtime installed
- Extra courses: `out-discs/*.acornbundle.zip` (twelve zips, including a copy of the bundled Latin course)

You do not need a network connection after the files are on the device.

---

## 1. Install the app

1. **Android.** Install the APK. If the phone warns that the app is from an unknown source or is signed for debugging, that is expected. Open Acorn.
2. **Windows.** Unzip the Windows zip. Run `Acorn.exe`. If Windows asks for the WebView2 Runtime, install it and try again.
3. Look for: the app opens to a library of installed courses, with no sign-in screen and no crash.

☐ Android  
☐ Windows

---

## 2. First launch — the Latin course is already there

1. On a fresh install (or after clearing the app’s data), open the app and wait a moment.
2. Look for: **one** course card is already in the library, for Level 1 Classical Latin. You did not have to pick a file.
3. Open **Install / Add course**. Look for: the Latin course is not offered again (it is already installed). You should see a way to choose a file or a folder, and not a list of eleven other pre-loaded courses.

☐ Android  
☐ Windows

---

## 3. Play a short stretch of the Latin course

1. Open the Latin course. If a notices or credits screen appears first, read it and confirm you have read it. After that, opening the course again should go straight to the lesson list.
2. Start the first unlocked lesson. Play at least:
   - one item the app only shows you (not scored)
   - one multiple-choice item: pick a wrong answer once, then the right one
   - one typing item, using the on-screen keyboard if there is one
3. Look for:
   - spoken audio plays when you tap a word or a play control
   - a wrong answer is clearly marked, and the right answer is shown
   - a right answer is clearly marked, not only by colour (there should also be a word, a tick, or a sound)
   - after you finish the lesson, it is marked done on the lesson list, and that mark is still there if you leave and come back

☐ Android  
☐ Windows

---

## 4. Playback speed

1. In a lesson, play the same word at the slower speeds if the course offers them (native, slower, slowest).
2. Look for: the slower takes really are slower, not just quieter, and the buttons are easy to tell apart.

☐ Android  
☐ Windows

---

## 5. Leave mid-lesson and come back

1. Start a lesson, answer at least one item, then leave the app (home screen, or switch away) and return.
2. Look for: you are back in the same lesson, and the answers you already confirmed are still there.
3. Optional harder check: force-stop the app (Android: Force stop; Windows: End task) and reopen it. Earlier confirmed answers should still be there; at most the item you were in the middle of may need doing again.

☐ Android — leave and return  
☐ Windows — leave and return  
☐ Android — force stop (optional)  
☐ Windows — end task (optional)

---

## 6. Remove the bundled Latin course, then put it back

1. From the library, remove the Latin course. When asked, choose to **forget** its progress for this step.
2. Look for: the library is empty.
3. Close the app fully and open it again.
4. Look for: the Latin course does **not** come back on its own. First-run install happens only once.
5. Open **Install / Add course** and install the Latin course again from the list (or from its zip in `out-discs/`).
6. Look for: it appears in the library and opens normally.

☐ Android  
☐ Windows

---

## 7. Add another course from a zip

1. Copy one of the other zips from `out-discs/` onto the device (for example Level 1 Ecclesiastical Latin, or a Greek course).
2. In the app, open **Install / Add course**, choose **Choose files**, and pick that zip.
3. Look for: the new course appears in the library, with the right name and level, and it opens. A short lesson should start if that level is not waiting on another course.
4. If you also install a Level 2 or 3 of the same language, look for: the library groups them in level order, and Level 2 still opens even if you have not finished Level 1.

☐ Android  
☐ Windows

---

## 8. Keep or delete progress when you remove a course

1. Finish at least one lesson on a course, then remove the course and choose to **keep** progress.
2. Look for: the course leaves the library, and Settings still mentions that progress.
3. Install the same course again.
4. Look for: a message that your progress was kept, and the finished lesson still shows as done.
5. Remove it again and choose to **forget** progress. Look for: Settings no longer lists that course’s progress.

☐ Android  
☐ Windows

---

## 9. If you are upgrading from 0.5.0

Do this on a device that already has 0.5.0 installed, with some Latin lesson progress, **before** you install 0.6.0. If you are starting fresh, skip this section.

1. Note which Latin lessons are already done.
2. Install 0.6.0 over 0.5.0 (Android: install the new APK on top; Windows: replace the unzipped 0.5.0 folder with the 0.6.0 files, or run the new `Acorn.exe` in place of the old one, keeping the same app data).
3. Open the app.
4. Look for: the app starts without asking you to start over, the Latin course is still there, and the lessons you had finished are still marked done. Nothing should have been silently wiped.

☐ Android  
☐ Windows  
☐ Skipped — no 0.5.0 data on this device

---

## 10. Backup and restore

1. In Settings, export a backup. Save the file somewhere you can find.
2. Use the option to wipe or start fresh, so the library is empty.
3. Import the backup.
4. Look for: the courses and the finished lessons you had are back. (You may still need to install a course file again if the backup holds progress but not the course media — follow what the app tells you.)

☐ Android  
☐ Windows

---

## 11. Offline

1. Turn on airplane mode (or unplug the network).
2. Open an already-installed course and play part of a lesson, including audio.
3. Look for: everything still works, with no error about being offline.

☐ Android  
☐ Windows

---

## 12. Speaking items (optional)

1. If a lesson asks you to speak, allow the microphone only when the app asks for it — not earlier, on first launch.
2. Say the word, or decline the microphone.
3. Look for: a score or a “could not hear you” message, and a way to go on even if you skip or decline. The app should not freeze if there is no microphone.

☐ Android  
☐ Windows  
☐ Skipped

---

## 13. Other languages and the look of the text

1. If you installed a Greek course, open a lesson and look at a few words. Marks and accents should be readable, not empty boxes.
2. In Settings, switch the app’s own language if more than one is offered, or (on the phone) set the system language to one that uses another script, then reopen the app.
3. Look for: menu labels still readable, not empty boxes.
4. Optional: turn on the system screen reader (TalkBack or Narrator) and walk the library and one choice item. Controls should have names, and a right or wrong answer should be announced, not only shown in colour.

☐ Greek text  
☐ App labels  
☐ Screen reader (optional)

---

## 14. Storage and uninstalling the app

1. With a course installed, look in Settings (or the system app-info screen) at how much space the app is using. After you remove a course, that figure should drop.
2. Uninstall the app, then install 0.6.0 again. Note whether your progress came back or you were treated as a new user. Either is fine — just write down which one you saw.

☐ Space drops after removing a course  
☐ After uninstalling the app: progress kept / progress gone (circle one)

---

## What to send back

For anything that failed: the step number, Android or Windows, and a sentence or screenshot of what went wrong. If a course would not install, say which zip you picked. You do not need to return the private course file; it is not part of this release.
