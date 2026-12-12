pub const READY: &str = "可以开始";
pub const DIRTY: &str = "有还没提交的修改";
pub const UNPUSHED: &str = "已提交，还没推送到你的分支";
pub const PUSHED_NOT_SHARED: &str = "已推送，还没交给大家";
pub const REMOTE_NEWER: &str = "共享文件夹有新版本，请先拉取";
pub const ON_SHARE: &str = "这是共享磁盘上的项目，不能在这里改";
pub const UNREADABLE: &str = "现在读不到共享磁盘";
pub const WRONG_BRANCH: &str = "当前不是你的工作分支";

pub const BLOCK_TITLE: &str = "这是共享磁盘上的项目，不能在这里改。";
pub const BLOCK_BODY: &str = "请回到自己电脑上的 OpenDesign 工作区。";
pub const WONT_TAKE: &str = "程序不会覆盖或收走那些修改。";

pub const PULL_FIRST: &str = "先提交再拉取";
pub const COMMIT_FIRST_HAND: &str = "先提交再交给大家";
pub const NOTHING_TO_COMMIT: &str = "没有要提交的修改";
pub const SHARE_DIRTY: &str = "共享文件夹里有直接修改，不能交给大家";
pub const SHARE_DIRTY_LINK: &str =
    "共享文件夹里有直接修改，第一版不会把它们收进历史。需要管理员在共享磁盘上处理完，才能衔接。";
pub const PUSH_REJECTED: &str = "你的分支在共享磁盘上有这台电脑没有的提交，请先拉取。";
pub const CONFLICT: &str = "有文件需要在 OpenDesign 里改完再提交";
pub const MARKER: &str = "这个文件里还有冲突标记";
pub const OTHER_HISTORY: &str = "这份工作区已经有别的 Git 历史";
pub const LARGE: &str = "这个文件很大，默认不提交";
pub const LARGE_HINT: &str = "大文件会让共享磁盘上的仓库变大。";
pub const HAND_STOP: &str = "交给大家停住了，共享文件夹还是原来的版本";
pub const MAIN_MOVED: &str = "共享文件夹刚被别人更新";
pub const BARE: &str = "这份目录没有可打开的项目文件";
pub const NOT_ON_BRANCH: &str = "共享文件夹现在不在一个分支上";
pub const RECEIVE_CONFLICT: &str = "共享仓库已有不同的接收设置，没有覆盖。";
pub const NO_GIT_BUNDLE: &str = "没有找到随程序安装的 Git，请重新安装。";
pub const NEED_SHARE_ROOT: &str = "先设置共享根目录";
pub const ALREADY_LATEST: &str = "已经是最新";
pub const PUSHED: &str = "已经推送到你的分支";
pub const PUSH_UNCHANGED: &str = "你的分支已经是共享磁盘上的这一版";
pub const HANDED: &str = "已经交给大家";
pub const COMMITTED: &str = "已经提交";
pub const NOT_THIS_TIME: &str = "这次没有做成，共享文件夹保持原样。";
pub const OPEN_LOCAL: &str = "打开本机工作区";
pub const GO_SCAN: &str = "去扫描衔接";
pub const BOOTSTRAP_MESSAGE: &str = "建立共享项目";
pub const OUTSIDE_ROOT: &str = "共享路径不在共享根目录里";
pub const ROOT_MISMATCH: &str = "共享根目录和已经写在共享磁盘上的记录不一致";
pub const ROOT_UNREADABLE: &str = "现在读不到这个共享根目录";
pub const NO_AUTO_LOCAL: &str =
    "没有自动找到 OpenDesign 工作区，可以用「添加本机文件夹」选一个目录。";
pub const REASON_CONFIG: &str = "已经衔接过";
pub const REASON_MARKER: &str = "本机记录指向这里";
pub const REASON_TITLE: &str = "标题相同";
pub const REASON_DIR: &str = "文件夹名相同";
pub const RESUME_PULL: &str = "改完的文件已经提交，可以再次拉取。";
pub const RESUME_HAND: &str = "改完的文件已经提交，可以再次交给大家。";
pub const SHARE_MISSING_FILE: &str = "（共享文件夹里没有这个文件）";
pub const MINE_MISSING_FILE: &str = "（你的版本里没有这个文件）";

pub const LARGE_FILE_BYTES: u64 = 50 * 1024 * 1024;
