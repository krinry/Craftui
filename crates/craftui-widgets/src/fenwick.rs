//! `O(log N)` Fenwick-tree (Binary Indexed Tree) prefix-sum table for variable-height `VirtualList` (`GAP-UI-03`).

/// Maintains per-item extents for virtualized lists/grids with `O(log N)` height updates,
/// prefix offsets, and scroll-offset-to-index lookups.
#[derive(Debug, Clone)]
pub struct FenwickHeights {
    item_count: usize,
    estimated_extent: f32,
    extents: Vec<f32>,
    tree: Vec<f32>,
}

impl FenwickHeights {
    pub fn new(item_count: usize, estimated_extent: f32) -> Self {
        let est = estimated_extent.max(1.0);
        let extents = vec![est; item_count];
        let mut tree = vec![0.0; item_count + 1];
        for (i, &val) in extents.iter().enumerate() {
            let mut idx = i + 1;
            while idx <= item_count {
                tree[idx] += val;
                idx += idx & idx.wrapping_neg();
            }
        }
        Self {
            item_count,
            estimated_extent: est,
            extents,
            tree,
        }
    }

    pub fn len(&self) -> usize {
        self.item_count
    }

    pub fn is_empty(&self) -> bool {
        self.item_count == 0
    }

    pub fn extent(&self, index: usize) -> f32 {
        self.extents
            .get(index)
            .copied()
            .unwrap_or(self.estimated_extent)
    }

    /// Update an item's measured extent and return the signed delta (`new - old`).
    pub fn set_extent(&mut self, index: usize, new_extent: f32) -> f32 {
        if index >= self.item_count {
            return 0.0;
        }
        let clamped = new_extent.max(1.0);
        let delta = clamped - self.extents[index];
        if delta.abs() < 1e-4 {
            return 0.0;
        }
        self.extents[index] = clamped;
        let mut idx = index + 1;
        while idx <= self.item_count {
            self.tree[idx] += delta;
            idx += idx & idx.wrapping_neg();
        }
        delta
    }

    /// Sum of extents for items `[0, count)` in `O(log N)`.
    pub fn prefix_sum(&self, count: usize) -> f32 {
        let mut idx = count.min(self.item_count);
        let mut sum = 0.0;
        while idx > 0 {
            sum += self.tree[idx];
            idx -= idx & idx.wrapping_neg();
        }
        sum
    }

    /// Total scrollable extent of all items.
    pub fn total_extent(&self) -> f32 {
        self.prefix_sum(self.item_count)
    }

    /// Find the first item index whose end offset exceeds `scroll_offset` in `O(log N)`.
    pub fn find_index_for_offset(&self, scroll_offset: f32) -> usize {
        if self.item_count == 0 || scroll_offset <= 0.0 {
            return 0;
        }
        let mut pos = 0usize;
        let mut acc = 0.0f32;
        let mut step = 1usize;
        while step <= self.item_count {
            step <<= 1;
        }
        step >>= 1;
        while step > 0 {
            let next = pos + step;
            if next <= self.item_count && acc + self.tree[next] <= scroll_offset {
                acc += self.tree[next];
                pos = next;
            }
            step >>= 1;
        }
        pos.min(self.item_count.saturating_sub(1))
    }

    /// Return the visible `[start, end)` range for `[scroll_offset, scroll_offset + viewport]` plus `overscan`.
    pub fn visible_range(
        &self,
        scroll_offset: f32,
        viewport: f32,
        overscan: usize,
    ) -> (usize, usize) {
        if self.item_count == 0 {
            return (0, 0);
        }
        let first = self.find_index_for_offset(scroll_offset);
        let last = self.find_index_for_offset(scroll_offset + viewport.max(0.0));
        let start = first.saturating_sub(overscan);
        let end = (last + 1 + overscan).min(self.item_count);
        (start, end)
    }
}
