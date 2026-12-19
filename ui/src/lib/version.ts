/// 版本号唯一真源是仓库根 version.env → 同步到 ui/package.json；界面不再手写版本。
import pkg from "../../package.json";

export const APP_VERSION: string = pkg.version;
