# K09 多 Spec 复验

2026-12-17 · refactor/K09 · [O20](../decisions/0028-knowledge-sharing.md) · FR-KN-16、19、21

## 开工基线及清单

8a955e5 加已有工作区。v38 只有项目指针。发布另一 Spec 时会按新 Spec 查旧版而失败。没有只读引用、拆并去向或外部导出入口。

| 卡 | 动作 | 判据 |
|---|---|---|
| A | 旧指针升级、同名节点、两份发布、引用和撤销、跨项目、证据撤回 | 独立版本和旧入口均能回读。仅返回指定问题，引用不授写权，失效不回填 |
| B | 拆分、合并、旧链接、重试、越界和重启 | 保留所有去向及旧版，当前不再含旧事实，禁止改写旧节点或回环 |
| C | 预览、确认、重试、手改、依据变化、恢复 | 受控文件名，拒绝覆盖和过期计划，保留原文件与恢复副本 |

## 派发与审核

通过 apiarist orchestration/scope/create 在仓外隔离空项目按引用、拆并、导出串行派发三张脱敏卡，规则正文随卡。三个 scope_id 均匹配同一编排，指定模型和规则前缀核验通过。三卡 verified，已逐项核对声明与 audit.md，关闭内核。模型只设计负例，不计为独立反审或测试实测。A 卡以文件写权举例，B 卡使用任务术语，实际验收分别落到知识节点写入和旧 ID 解析。C 卡的文件冲突和恢复通过真实临时文件验证。

## 本机接口

沿用 knowledge/reader/get、knowledge/reader/change 及 knowledge/reader/publish。传 projectId、specId、request，禁止模型代签。先读 review 取得 revision 和 key。请求中 change 动作传 baseline、key 和单项 change 对象，重试同一键须保持整个请求一致。写入后按最新基线重读。主端和接收端各自 prepare、显式 publish，旧入口不指定 specId 时读项目最近切换的发布。

| 用途 | request 或 change | 返回与失效 |
|---|---|---|
| 只读引用 | 接收端 change 传 Reference，字段 owner 为主 Spec ID，node 为已发布的主节点 ID，enabled 为布尔值 | review.references 列出绑定。关闭后 follow 失败，原 Spec 可独立访问。关联本身不写入接收端发布内容 |
| 读取 | get 的 action 为 follow，传 node | 同事务检查主端与接收端、已发布集合及今日有效证据，仅返回这个问题。跨节点依赖无法闭合则省略整句并标缺口 |
| 拆并 | 主端 change 传 Reshape，from 和 to 都为节点 ID 数组 | 一拆多或多合一，涉及的非根叶节点须互异且在本 Spec 内。先建目标，旧节点退出当前读，原版本可查。review.redirects 保留去向。旧引用 follow 返回 choices 和 routes，需显式重新引用已发布的新节点 |
| 导出 | get 的 action 为 exportPreview，再向 change 传 action 为 export 与原样 plan | 计划含路径、正文、摘要、版本及 create、same 或 conflict。仅导出所在 Spec，目标和观察分列。确认时重新核对。文件已相同可幂等重试，手改、改向、路径伪造或证据失效均停止 |

恢复副本位于内核数据目录。项目文件和副本独立，文件名含完整内容摘要。分别在目标所在目录写临时文件并同步，再以硬链接无覆盖安装。若确认失败，保留已完成的副本。先另存手改文件，再重新预览确认。文件系统不支持硬链接则报错，无覆盖降级。已导出文件是离线快照，后续撤权不会远程删除副本。未验证断电后的目录项持久性，异常退出可能留下暂存文件。

## 复验结果

Windows 下 cargo test -p apiarist-core --offline --lib knowledge 跑出 98 通过、0 失败、0 忽略，含手工及自动两轮 1–22。新用例在 crates/apiarist-core/src/knowledge/tests/tree 的 sharing.rs 和 export.rs。首次撤证测试的证据位于项目外，绑定后已被过滤。修正夹具并断言预览含已验证观察后，原计划在撤证时被拒。

另以独立临时配置和目录启动新编译的 apiarist serve。CLI rpc 走 project/create 与 knowledge/spec/create，依次创建 A、B 的同名根，A 发布后 B 只读引用 A 再发布。关闭并重启进程，follow 返回 A 的原版本，B 导出预览仅含 B 的节点。确认后对项目文件和恢复副本分别计算 SHA-256，均与计划相符。已关闭测试内核。真实用户项目未导出。

本轮限本机单用户 RPC。没有新增原生选择、引用或导出控件。没有跨项目共享、跨 Spec 转移主归属、自动迁移旧事实、任意路径写入或对外发送。建议接下来验证原生工作流与授权提示。

## 批末门禁

cargo test --workspace --offline --no-fail-fast 共 16 组，1169 通过、0 失败、2 忽略（内网窗口探测和模型裁决），含视图 286 通过。全目标 Clippy 零警告，格式、单文件行数、生产 panic、UI 盘点、集成清单、文档与差异检查通过。模式扫描 0 错误、87 提示，文档自测 13 通过。预热后构建墙钟 5 对均在预算内，噪声对 0。未新增依赖或 unsafe。导出只在本机 Windows 临时项目验证，未实测其他平台或不支持硬链接的文件系统。
