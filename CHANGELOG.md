# Changelog

Backups App is a portable folder backup tool for Windows. It saves your folders to a single ZIP
file. This page tells you what is new in each version.

## Unreleased

### Keep different backups, each with its own folders and destination

Click the **New backup** tab to add a backup with its own sources, exclusions and destination.
For example, save your documents to an external drive and your work projects to a different
folder. Each backup has a tab at the top of the window: click a tab to see that backup, and click
**Back up now** to save it. When you change to a different backup, the green line moves to its tab
and its settings slide in from the side of the window, so you always know which backup you see.

Write a name for each backup in **Name**. Its ZIP files start with that name, such as
`documents-2026-12-14-18-30-00.zip`, so you can see which backup made each file. Each backup also
shows the date and size of its own last backup.

Your current settings become the first backup, named `backup`. Its files keep the same names as
before.

### Know before the copy starts if your backup may not fit

If your files use more space than the destination has free, Backups App tells you both sizes before
it copies anything. Click **Back up anyway** to continue, because the ZIP is compressed and can
still fit. Or click **Cancel**, free some space and back up again. You do not have to wait for a
long copy to find that the disk is full.

## 0.1.0 - 2026-11-23

This is the first version of Backups App. You choose your folders once, and from then on one click
saves all of them to a new ZIP file.

### Back up all your folders with one click

Add the folders you want to keep safe, choose a destination (for example, an external drive) and
click **Back up now**. Backups App saves everything to a single file named with the date and time,
such as `backup-2026-11-23-18-30-00.zip`. Each backup is a new file, so your earlier backups stay
as they were.

Backups App remembers your folders. The next time, open the application and click **Back up now**.

### Skip the files you do not need

Add names such as `node_modules`, `*.tmp` or `Thumbs.db` to **Exclusions**, and Backups App skips
them. Your backups are smaller and finish sooner.

### No broken backups, and you see which files Backups App skipped

Backups App never replaces a file in the destination folder. If you cancel a backup, or if it fails,
Backups App removes the incomplete file, so you never find a broken ZIP next to your good ones.

If Backups App cannot open a file (for example, because a different program uses it), it continues
with the other files. At the end, it shows you which files it skipped, so you can close that
program and back up again.

### No time lost on files that are already compressed

Photos, videos, music, PDF files and Word, Excel and PowerPoint files are already compressed.
Backups App copies them as they are, because a second compression does not make them smaller.

### Run Backups App without installing it

Download `backups-0.1.0-portable.zip`, extract `backups.exe` and run it. To use Backups App on a
different computer or from a USB drive, copy its folder.
