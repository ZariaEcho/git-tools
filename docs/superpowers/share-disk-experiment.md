# 共享磁盘试验

两台 Windows 电脑都能读写同一个空文件夹。不要把路径指到正在使用的正式项目。甲乙已经通过的共享根目录是 `\\192.168.0.111\共享磁盘`，试验项目在它下面的 `odgit-试验`。下面的命令仍把路径写成参数，后续在这两台电脑上继续时用这个根目录。

Git 只从 `odgit-experiment` 里的那一个模块调用。脚本不读取 PATH 上的 git。`-GitExe` 指向 MinGit 的 `cmd\git.exe`。可以从 [MinGit 2.47.1 64-bit](https://github.com/git-for-windows/git/releases/download/v2.47.1.windows.1/MinGit-2.47.1-64-bit.zip) 解压得到。

先在仓库里构建一次：

```text
cargo build --release --manifest-path src-tauri/Cargo.toml --bin odgit-experiment
```

然后按顺序，每一步看到成功句子再进行下一步。

电脑甲：

```text
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\share-disk-experiment.ps1 -ShareUnc '\\nas\设计\odgit-试验' -Role jia -Phase setup -GitExe 'C:\Tools\MinGit\cmd\git.exe'
```

电脑乙：

```text
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\share-disk-experiment.ps1 -ShareUnc '\\nas\设计\odgit-试验' -Role yi -Phase see-old -GitExe 'C:\Tools\MinGit\cmd\git.exe'
```

电脑甲 `-Phase handover`。电脑乙 `-Phase see-new`。电脑乙 `-Phase prepare`。电脑甲 `-Phase second`。电脑乙 `-Phase conflict`。电脑甲 `-Phase direct-edit`。

成功时分别打印：

- setup：个人分支已推送，共享文件仍是 MAIN-V1
- see-old：共享文件仍是 MAIN-V1
- handover：共享文件已是 JIA-V1
- see-new：共享文件已是 JIA-V1
- prepare：乙的个人分支已推送，共享文件仍是 JIA-V1
- second：共享文件已是 JIA-V2
- conflict：共享文件已是 YI-RESOLVED，甲的提交还在
- direct-edit：直接修改还在，交给大家被拦住

这四段对应规格 13.2：个人分支推送不改变可见文件；交给大家之后可见文件更新；后提交的人停在冲突，改完本机文件再提交并再次交给大家，先提交的内容仍在历史里；直接改共享文件会被拦住，改动还在。
