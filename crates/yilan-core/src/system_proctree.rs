//! 进程树与单进程详情的纯逻辑：建树、防环、排序、截断。
//!
//! 原始数据（sysinfo + libproc）由 `yilan-metrics` 装配，这里只做「平表 → 树」。

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// 树节点上限（面板只画可视层，超出截断避免一次拉几百节点）。
pub const TREE_MAX_NODES: usize = 600;
/// 深度上限（root 为 0）。
pub const TREE_MAX_DEPTH: u8 = 8;

/// 一个进程的平表条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessNode {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    /// 0..=1（sysinfo 口径）；读不到为 None。
    pub cpu: Option<f32>,
    /// 常驻字节；0 视为不可得。
    pub mem: Option<u64>,
    /// 进程启动以来累计磁盘读字节；无权限 / 读不到为 None
    #[serde(default)]
    pub disk_read_bytes: Option<u64>,
    /// 进程启动以来累计磁盘写字节；无权限 / 读不到为 None
    #[serde(default)]
    pub disk_write_bytes: Option<u64>,
    /// 进程启动以来累计 GPU 执行时间（纳秒）；无 GPU 使用 / 拿不到为 None
    #[serde(default)]
    pub gpu_time_ns: Option<u64>,
    /// 采样窗口内 GPU 时间占比 0..=1；无基线为 None
    #[serde(default)]
    pub gpu_ratio: Option<f32>,
}

/// 树节点：字段内联（前端直接渲染，不用 node.node.pid）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessTreeNode {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cpu: Option<f32>,
    pub mem: Option<u64>,
    #[serde(default)]
    pub disk_read_bytes: Option<u64>,
    #[serde(default)]
    pub disk_write_bytes: Option<u64>,
    #[serde(default)]
    pub gpu_time_ns: Option<u64>,
    #[serde(default)]
    pub gpu_ratio: Option<f32>,
    pub children: Vec<ProcessTreeNode>,
}

impl ProcessTreeNode {
    fn from_node(node: &ProcessNode) -> Self {
        Self {
            pid: node.pid,
            ppid: node.ppid,
            name: node.name.clone(),
            cpu: node.cpu,
            mem: node.mem,
            disk_read_bytes: node.disk_read_bytes,
            disk_write_bytes: node.disk_write_bytes,
            gpu_time_ns: node.gpu_time_ns,
            gpu_ratio: node.gpu_ratio,
            children: Vec::new(),
        }
    }

    /// 子树规模（含自己）。
    pub fn size(&self) -> usize {
        1 + self
            .children
            .iter()
            .map(ProcessTreeNode::size)
            .sum::<usize>()
    }
}

/// 单进程详情。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ProcessDetail {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cpu: Option<f32>,
    pub mem: Option<u64>,
    /// 线程数（`proc_pidinfo(PROC_PIDLISTTHREADS)`）
    pub threads: Option<u32>,
    /// 打开的 fd 数（`proc_pidinfo(PROC_PIDLISTFDS)`）
    pub open_files: Option<u32>,
    /// 启动时刻（Unix 毫秒）。
    pub start_ms: Option<u64>,
    pub exe: Option<String>,
    /// 完整命令行；无权限读取时为 None。
    pub cmd: Option<String>,
    /// 进程启动以来累计磁盘读字节（`proc_pid_rusage`）；无权限 / 已退出为 None
    #[serde(default)]
    pub disk_read_bytes: Option<u64>,
    /// 进程启动以来累计磁盘写字节；无权限 / 已退出为 None
    #[serde(default)]
    pub disk_write_bytes: Option<u64>,
    /// 进程启动以来累计 GPU 执行时间（纳秒）；无 GPU 使用 / 拿不到为 None
    #[serde(default)]
    pub gpu_time_ns: Option<u64>,
    /// 250ms 采样窗口内 GPU 时间占比 0..=1；无基线为 None
    #[serde(default)]
    pub gpu_ratio: Option<f32>,
}

/// 平表 → 树。
///
/// - 父进程不在集合内 / `ppid == 0` / `ppid == pid` → 根；
/// - 环不递归（`visited` 兜底），不 panic；
/// - 节点超 `TREE_MAX_NODES` 或深度超 `TREE_MAX_DEPTH` 截断；
/// - 兄弟节点按 mem 降序、cpu 降序、pid 升序（Top 感更强的在上）。
pub fn build_tree(nodes: Vec<ProcessNode>) -> Vec<ProcessTreeNode> {
    let index: HashMap<u32, &ProcessNode> = nodes.iter().map(|node| (node.pid, node)).collect();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut roots: Vec<u32> = Vec::new();
    for node in &nodes {
        let parent = (node.ppid != 0 && node.ppid != node.pid && index.contains_key(&node.ppid))
            .then_some(node.ppid);
        match parent {
            Some(ppid) => children.entry(ppid).or_default().push(node.pid),
            None => roots.push(node.pid),
        }
    }
    sort_ids(&mut roots, &index);
    let mut visited: HashSet<u32> = HashSet::new();
    let mut budget = TREE_MAX_NODES;
    let mut tree = Vec::new();
    for pid in roots {
        if budget == 0 {
            break;
        }
        if let Some(node) = build_subtree(pid, 0, &index, &mut children, &mut visited, &mut budget)
        {
            tree.push(node);
        }
    }
    // 环（A↔B 互为父子）不会成为任何根的子树；兜底把它们当根挂回来，
    // 保证「每个进程都能在树上找到」，同时 visited 保证不会重复/递归。
    let mut leftovers: Vec<u32> = nodes
        .iter()
        .filter(|node| !visited.contains(&node.pid))
        .map(|node| node.pid)
        .collect();
    sort_ids(&mut leftovers, &index);
    for pid in leftovers {
        if budget == 0 {
            break;
        }
        if let Some(node) = build_subtree(pid, 0, &index, &mut children, &mut visited, &mut budget)
        {
            tree.push(node);
        }
    }
    tree
}

fn build_subtree(
    pid: u32,
    depth: u8,
    index: &HashMap<u32, &ProcessNode>,
    children: &mut HashMap<u32, Vec<u32>>,
    visited: &mut HashSet<u32>,
    budget: &mut usize,
) -> Option<ProcessTreeNode> {
    if *budget == 0 || depth > TREE_MAX_DEPTH || !visited.insert(pid) {
        return None;
    }
    let source = index.get(&pid)?;
    *budget -= 1;
    let mut node = ProcessTreeNode::from_node(source);
    if depth == TREE_MAX_DEPTH {
        return Some(node);
    }
    let mut kids = children.remove(&pid).unwrap_or_default();
    sort_ids(&mut kids, index);
    for kid in kids {
        if *budget == 0 {
            break;
        }
        if let Some(child) = build_subtree(kid, depth + 1, index, children, visited, budget) {
            node.children.push(child);
        }
    }
    Some(node)
}

fn sort_ids(ids: &mut [u32], index: &HashMap<u32, &ProcessNode>) {
    ids.sort_by(|a, b| {
        let left = index.get(a);
        let right = index.get(b);
        let mem = right
            .and_then(|node| node.mem)
            .unwrap_or(0)
            .cmp(&left.and_then(|node| node.mem).unwrap_or(0));
        if mem != std::cmp::Ordering::Equal {
            return mem;
        }
        let cpu = right
            .and_then(|node| node.cpu)
            .unwrap_or(0.0)
            .partial_cmp(&left.and_then(|node| node.cpu).unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal);
        if cpu != std::cmp::Ordering::Equal {
            return cpu;
        }
        a.cmp(b)
    });
}

/// 名称 / pid 过滤：大小写不敏感的包含匹配；空关键字不过滤。
pub fn matches_query(name: &str, pid: u32, query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return true;
    }
    if let Ok(wanted) = query.parse::<u32>() {
        if wanted == pid {
            return true;
        }
    }
    name.to_ascii_lowercase().contains(&query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(pid: u32, ppid: u32, name: &str, mem: u64) -> ProcessNode {
        ProcessNode {
            pid,
            ppid,
            name: name.to_string(),
            cpu: Some(0.01),
            mem: Some(mem),
            disk_read_bytes: None,
            disk_write_bytes: None,
            gpu_time_ns: None,
            gpu_ratio: None,
        }
    }

    #[test]
    fn builds_parent_child_tree() {
        let tree = build_tree(vec![
            node(1, 0, "launchd", 10),
            node(100, 1, "node", 900),
            node(101, 1, "Chrome", 1_200),
            node(200, 100, "worker", 50),
            node(300, 999, "orphan", 5),
        ]);
        // 根：launchd 与孤儿进程；兄弟按 mem 降序（Chrome > node）
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].pid, 1);
        assert_eq!(tree[0].children[0].name, "Chrome");
        assert_eq!(tree[0].children[1].name, "node");
        assert_eq!(tree[0].children[1].children[0].name, "worker");
        assert_eq!(tree[1].name, "orphan");
        assert_eq!(tree[0].size(), 4);
    }

    #[test]
    fn self_parent_and_cycles_do_not_recurse() {
        let tree = build_tree(vec![
            node(10, 10, "self", 1),
            node(20, 21, "a", 1),
            node(21, 20, "b", 1),
        ]);
        // 自指是根；A↔B 互为父，环里挑一个当根挂回来，不无限递归、不丢进程
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].size(), 1);
        assert_eq!(tree[1].size(), 2, "A↔B 不可丢：一个当根、另一个当子节点");
    }

    #[test]
    fn depth_and_node_budget_truncate() {
        let mut nodes = vec![node(1, 0, "root", 1)];
        for index in 2..=TREE_MAX_DEPTH as u32 + 4 {
            nodes.push(node(index, index - 1, "chain", 1));
        }
        let tree = build_tree(nodes);
        let mut depth = 0;
        let mut cursor = &tree[0];
        while let Some(next) = cursor.children.first() {
            depth += 1;
            cursor = next;
        }
        assert_eq!(depth, TREE_MAX_DEPTH as usize);

        let wide: Vec<ProcessNode> = (0..TREE_MAX_NODES as u32 + 50)
            .map(|pid| node(pid + 1, 0, "wide", 1))
            .collect();
        let tree = build_tree(wide);
        assert_eq!(tree.len(), TREE_MAX_NODES);
    }

    #[test]
    fn missing_mem_sorts_last() {
        let mut nodes = vec![node(1, 0, "root", 0), node(2, 1, "no-mem", 0)];
        nodes[1].mem = None;
        let tree = build_tree(nodes);
        assert_eq!(tree[0].children.len(), 1);
        assert_eq!(tree[0].children[0].mem, None);
    }

    #[test]
    fn query_matches_name_or_pid() {
        assert!(matches_query("Google Chrome", 123, "chrome"));
        assert!(matches_query("Google Chrome", 123, "123"));
        assert!(matches_query("Google Chrome", 123, "  "));
        assert!(!matches_query("Google Chrome", 123, "456"));
        assert!(!matches_query("Google Chrome", 123, "safari"));
    }
}
