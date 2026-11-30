use std::collections::{BTreeMap, BTreeSet};

use incrementalmerkletree::Address;
use shardtree::{
    LocatedPrunableTree, PrunableTree,
    store::{Checkpoint, ShardStore},
};
use zcash_protocol::consensus::BlockHeight;

/// Makes idle checkpoints visible to insertion-time pruning without storing rows or retention
/// markers for positions whose subtrees may not have been written yet.
pub(super) struct StagedCheckpoints<'a, S> {
    store: &'a mut S,
    checkpoints: BTreeMap<BlockHeight, Checkpoint>,
}

impl<'a, S: ShardStore<CheckpointId = BlockHeight>> StagedCheckpoints<'a, S> {
    pub(super) fn new(store: &'a mut S, checkpoints: BTreeMap<BlockHeight, Checkpoint>) -> Self {
        Self { store, checkpoints }
    }

    pub(super) fn persist(self, retained: &BTreeSet<BlockHeight>) -> Result<(), S::Error> {
        for (height, checkpoint) in self.checkpoints {
            self.store.add_checkpoint(height, checkpoint)?;
            if retained.contains(&height) {
                self.store.add_retained_checkpoint(height)?;
            }
        }
        Ok(())
    }
}

impl<S: ShardStore<CheckpointId = BlockHeight>> ShardStore for StagedCheckpoints<'_, S> {
    type H = S::H;
    type CheckpointId = BlockHeight;
    type Error = S::Error;

    fn get_shard(
        &self,
        root: Address,
    ) -> Result<Option<LocatedPrunableTree<Self::H>>, Self::Error> {
        self.store.get_shard(root)
    }

    fn last_shard(&self) -> Result<Option<LocatedPrunableTree<Self::H>>, Self::Error> {
        self.store.last_shard()
    }

    fn put_shard(&mut self, subtree: LocatedPrunableTree<Self::H>) -> Result<(), Self::Error> {
        self.store.put_shard(subtree)
    }

    fn get_shard_roots(&self) -> Result<Vec<Address>, Self::Error> {
        self.store.get_shard_roots()
    }

    fn truncate_shards(&mut self, index: u64) -> Result<(), Self::Error> {
        self.store.truncate_shards(index)
    }

    fn get_cap(&self) -> Result<PrunableTree<Self::H>, Self::Error> {
        self.store.get_cap()
    }

    fn put_cap(&mut self, cap: PrunableTree<Self::H>) -> Result<(), Self::Error> {
        self.store.put_cap(cap)
    }

    fn min_checkpoint_id(&self) -> Result<Option<BlockHeight>, Self::Error> {
        Ok(self
            .store
            .min_checkpoint_id()?
            .into_iter()
            .chain(self.checkpoints.keys().copied())
            .min())
    }

    fn max_checkpoint_id(&self) -> Result<Option<BlockHeight>, Self::Error> {
        Ok(self
            .store
            .max_checkpoint_id()?
            .into_iter()
            .chain(self.checkpoints.keys().copied())
            .max())
    }

    fn add_checkpoint(
        &mut self,
        height: BlockHeight,
        checkpoint: Checkpoint,
    ) -> Result<(), Self::Error> {
        self.store.add_checkpoint(height, checkpoint)
    }

    fn checkpoint_count(&self) -> Result<usize, Self::Error> {
        let mut count = self.store.checkpoint_count()?;
        for height in self.checkpoints.keys() {
            count += usize::from(self.store.get_checkpoint(height)?.is_none());
        }
        Ok(count)
    }

    fn get_checkpoint_at_depth(
        &self,
        depth: usize,
    ) -> Result<Option<(BlockHeight, Checkpoint)>, Self::Error> {
        if self.checkpoints.is_empty() {
            return self.store.get_checkpoint_at_depth(depth);
        }
        let mut checkpoints = BTreeMap::new();
        self.for_each_checkpoint(usize::MAX, |height, checkpoint| {
            checkpoints.insert(*height, checkpoint.clone());
            Ok(())
        })?;
        Ok(checkpoints.into_iter().rev().nth(depth))
    }

    fn get_checkpoint(&self, height: &BlockHeight) -> Result<Option<Checkpoint>, Self::Error> {
        match self.checkpoints.get(height) {
            Some(checkpoint) => Ok(Some(checkpoint.clone())),
            None => self.store.get_checkpoint(height),
        }
    }

    fn with_checkpoints<F>(&mut self, limit: usize, visit: F) -> Result<(), Self::Error>
    where
        F: FnMut(&BlockHeight, &Checkpoint) -> Result<(), Self::Error>,
    {
        self.for_each_checkpoint(limit, visit)
    }

    fn for_each_checkpoint<F>(&self, limit: usize, mut visit: F) -> Result<(), Self::Error>
    where
        F: FnMut(&BlockHeight, &Checkpoint) -> Result<(), Self::Error>,
    {
        if self.checkpoints.is_empty() {
            return self.store.for_each_checkpoint(limit, visit);
        }

        let mut staged = self.checkpoints.iter().peekable();
        let mut remaining = limit;
        self.store
            .for_each_checkpoint(limit, |height, checkpoint| {
                while remaining > 0 && staged.peek().is_some_and(|(id, _)| *id <= height) {
                    let (id, staged_checkpoint) =
                        staged.next().expect("a staged checkpoint was peeked");
                    visit(id, staged_checkpoint)?;
                    remaining -= 1;
                }
                if remaining > 0 && !self.checkpoints.contains_key(height) {
                    visit(height, checkpoint)?;
                    remaining -= 1;
                }
                Ok(())
            })?;
        for (id, checkpoint) in staged.take(remaining) {
            visit(id, checkpoint)?;
        }
        Ok(())
    }

    fn update_checkpoint_with<F>(
        &mut self,
        height: &BlockHeight,
        update: F,
    ) -> Result<bool, Self::Error>
    where
        F: Fn(&mut Checkpoint) -> Result<(), Self::Error>,
    {
        if let Some(checkpoint) = self.checkpoints.get_mut(height) {
            update(checkpoint)?;
            Ok(true)
        } else {
            self.store.update_checkpoint_with(height, update)
        }
    }

    fn remove_checkpoint(&mut self, height: &BlockHeight) -> Result<(), Self::Error> {
        self.store.remove_checkpoint(height)?;
        self.checkpoints.remove(height);
        Ok(())
    }

    fn add_retained_checkpoint(&mut self, height: BlockHeight) -> Result<(), Self::Error> {
        self.store.add_retained_checkpoint(height)
    }

    fn remove_retained_checkpoint(&mut self, height: &BlockHeight) -> Result<(), Self::Error> {
        self.store.remove_retained_checkpoint(height)
    }

    fn retained_checkpoints(&self) -> Result<BTreeSet<BlockHeight>, Self::Error> {
        let mut retained = self.store.retained_checkpoints()?;
        retained.extend(self.checkpoints.keys().copied());
        Ok(retained)
    }

    fn truncate_checkpoints_retaining(&mut self, height: &BlockHeight) -> Result<(), Self::Error> {
        self.store.truncate_checkpoints_retaining(height)?;
        self.checkpoints.retain(|id, _| id <= height);
        if let Some(checkpoint) = self.checkpoints.get_mut(height) {
            *checkpoint = Checkpoint::from_parts(checkpoint.tree_state(), BTreeSet::new());
        }
        Ok(())
    }
}
