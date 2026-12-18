---
default: patch
---

Thumbnails on network locations are read one file at a time from each server, only for what is on screen, not while a copy to or from that server runs, and not for pictures above 16 MB; a server that stops answering no longer stalls the thumbnails of your own disks (#1606)

<!-- zh-TW -->
網路位置的縮圖現在對每台伺服器一次只讀一個檔案、只讀畫面上的項目、與該伺服器之間複製時暫停、超過 16 MB 的圖片不讀；伺服器不回應時也不會再拖住本機磁碟的縮圖 (#1606)

<!-- zh-CN -->
网络位置的缩略图现在对每台服务器一次只读一个文件、只读屏幕上的项目、与该服务器之间复制时暂停、超过 16 MB 的图片不读；服务器无响应时也不会再拖住本机磁盘的缩略图 (#1606)
