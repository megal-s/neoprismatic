//! Vector types capable of storing arbitrarily sized data without padding.
//!
//! These types are currently only really designed for chunk/block data, and so arent ever expected to store values with larger bit counts.

use std::{cmp::Ordering, io::Write, num::NonZeroU8};

use crate::num_traits::One;

/// [`BitVec`] that splits its `bits` into run length and value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunLengthBitVec {
    /// Number of bits to use for run length of each entry.
    run_bits: NonZeroU8,
    /// Number of bits to use for value of each entry.
    value_bits: NonZeroU8,
    /// Buffer to actually put stuff in.
    buffer: Vec<u8>,
    /// Number of entries.
    count: usize,
}

impl RunLengthBitVec {
    /// Creates a new [`RunLengthBitVec`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`RunLengthBitVec`] with the given bit and entry counts.
    pub fn new_sized(run_bits: NonZeroU8, value_bits: NonZeroU8, count: usize) -> Self {
        if count == 0 {
            return Self {
                run_bits,
                value_bits,
                buffer: Vec::new(),
                count,
            };
        }
        Self {
            run_bits,
            value_bits,
            buffer: vec![0; (run_bits.get() as usize + value_bits.get() as usize * count).div_ceil(8)],
            count,
        }
    }

    /// Returns a set of sum lengths for this.
    pub fn as_sum_lengths(&self) -> BitVec {
        if self.empty() {
            return BitVec::new();
        }

        let max_bits = NonZeroU8::new((usize::BITS - self.count.saturating_mul(1 << self.run_bits.get()).leading_zeros()) as u8).unwrap();
        let mut sums = self.as_sum_lengths_sized(max_bits);
        let req_bits = (u64::BITS - sums.get(sums.count - 1).leading_zeros()) as u8;
        if req_bits != max_bits.get() {
            sums.resize_bits(NonZeroU8::new(req_bits).unwrap_or(NonZeroU8::ONE));
        }
        sums
    }

    /// Returns a set of sum lengths for this with the given number of bits.
    /// 
    /// If `bits` is less than the number of bits required for the total sum, this will be malformed.
    pub fn as_sum_lengths_sized(&self, bits: NonZeroU8) -> BitVec {
        if self.empty() {
            return BitVec::new_sized(bits, 0);
        }

        let mut sums = BitVec::new_sized(bits, self.count);
        let mut sum = 0;
        for i in 0..self.count {
            sum += self.get_run(i);
            sums.set(i, sum);
        }
        sums
    }


    /// True if `count` is `0`.
    pub fn empty(&self) -> bool {
        self.count == 0
    }

    /// Number of entries.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Number of bits used for runs.
    pub fn run_bits(&self) -> NonZeroU8 {
        self.run_bits
    }

    /// Number of bits used for value.
    pub fn value_bits(&self) -> NonZeroU8 {
        self.value_bits
    }

    /// Number of bits used for each entry.
    pub fn entry_bits(&self) -> u8 {
        self.run_bits.get() + self.value_bits.get()
    }

    /// Returns an iterator over all entries in this [`RunLengthBitVec`].
    pub fn iter(&self) -> RunLengthBitVecIter<'_> {
        RunLengthBitVecIter { bitvec: self, index: 0 }
    }

    /// Returns an iterator over all split entries in this [`RunLengthBitVec`].
    pub fn iter_split(&self) -> RunLengthBitVecSplitIter<'_> {
        RunLengthBitVecSplitIter { inner: self.iter() }
    }

    /// Consumes `self` and returns an iterator over all split entries in this [`RunLengthBitVec`].
    pub fn into_iter_split(self) -> RunLengthBitVecSplitIntoIter {
        RunLengthBitVecSplitIntoIter { inner: self.into_iter() }
    }

    /// Splits an entry into its run length and value.
    pub fn split(&self, entry: u64) -> (u64, u64) {
        let mask = (1u64 << self.value_bits.get()) - 1;
        let run = (entry & !mask) >> self.value_bits.get();
        let value = entry & mask;
        (run, value)
    }

    /// Joins a run length and value into an entry.
    pub fn join(&self, run: u64, value: u64) -> u64 {
        let mask = (1u64 << self.value_bits.get()) - 1;
        value & mask | run << self.value_bits.get() & !mask
    }

    /// Returns the entry at the given index.
    pub fn get(&self, index: usize) -> u64 {
        let bit_index = self.entry_bits() as usize * index;
        read_buf(&self.buffer[(bit_index / 8)..], self.entry_bits(), (bit_index % 8) as u8)
    }

    /// Splits and returns the entry at the given index. 
    pub fn get_split(&self, index: usize) -> (u64, u64) {
        self.split(self.get(index))
    }

    /// Returns the run length at the given index.
    pub fn get_run(&self, index: usize) -> u64 {
        let bit_index = self.entry_bits() as usize * index + self.value_bits.get() as usize;
        read_buf(&self.buffer[(bit_index / 8)..], self.run_bits.get(), (bit_index % 8) as u8)
    }

    /// Returns the value at the given index.
    pub fn get_value(&self, index: usize) -> u64 {
        let bit_index = self.entry_bits() as usize * index;
        read_buf(&self.buffer[(bit_index / 8)..], self.value_bits.get(), (bit_index % 8) as u8)
    }

    /// Sets the entry at the given index.
    pub fn set(&mut self, index: usize, entry: u64) {
        let entry_bits = self.entry_bits();
        let bit_index = entry_bits as usize * index;
        write_buf(&mut self.buffer[(bit_index / 8)..], entry_bits, (bit_index % 8) as u8, entry & ((1 << entry_bits) - 1));
    }

    /// Joins and sets the entry at the given index.
    pub fn set_join(&mut self, index: usize, run: u64, value: u64) {
        self.set(index, self.join(run, value));        
    }

    /// Sets the run length at the given index.
    pub fn set_run(&mut self, index: usize, run: u64) {
        let bit_index = self.entry_bits() as usize * index + self.value_bits.get() as usize;
        let run_bits = self.run_bits.get();
        write_buf(&mut self.buffer[(bit_index / 8)..], run_bits, (bit_index % 8) as u8, run & ((1 << run_bits) - 1));
    }

    /// Sets the value at the given index.
    pub fn set_value(&mut self, index: usize, value: u64) {
        let bit_index = self.entry_bits() as usize * index;
        let value_bits = self.value_bits.get();
        write_buf(&mut self.buffer[(bit_index / 8)..], value_bits, (bit_index % 8) as u8, value & ((1 << value_bits) - 1));
    }

    /// Sets the entry at the given index and returns the previous value.
    pub fn replace(&mut self, index: usize, entry: u64) -> u64 {
        let entry_bits = self.entry_bits();
        let bit_index = entry_bits as usize * index;

        let buf_index = bit_index / 8;
        let bit_offset = (bit_index % 8) as u8;
        let previous = read_buf(&self.buffer[buf_index..], entry_bits, bit_offset);
        write_buf(&mut self.buffer[buf_index..], entry_bits, bit_offset, entry & ((1 << entry_bits) - 1));
        previous
    }

    /// Joins and sets the entry at the given index, returning the previous value.
    pub fn replace_join(&mut self, index: usize, run: u64, value: u64) -> (u64, u64) {
        let previous = self.replace(index, self.join(run, value));
        self.split(previous)
    }

    /// Sets the run length at the given index and returns the previous value.
    pub fn replace_run(&mut self, index: usize, run: u64) -> u64 {
        let bit_index = self.entry_bits() as usize * index + self.value_bits.get() as usize;
        let run_bits = self.run_bits.get();
        
        let buf_index = bit_index / 8;
        let bit_offset = (bit_index % 8) as u8;
        let previous = read_buf(&self.buffer[buf_index..], run_bits, bit_offset);
        write_buf(&mut self.buffer[buf_index..], run_bits, bit_offset, run & ((1 << run_bits) - 1));
        previous
    }

    /// Sets the value at the given index.
    pub fn replace_value(&mut self, index: usize, value: u64) -> u64 {
        let bit_index = self.entry_bits() as usize * index;
        let value_bits = self.value_bits.get();

        let buf_index = bit_index / 8;
        let bit_offset = (bit_index % 8) as u8;
        let previous = read_buf(&self.buffer[buf_index..], value_bits, bit_offset);
        write_buf(&mut self.buffer[buf_index..], value_bits, bit_offset, value & ((1 << value_bits) - 1));
        previous
    }

    /// Pushes a new entry onto the vec.
    pub fn push(&mut self, entry: u64) {
        self.resize_count(self.count + 1);
        self.set(self.count - 1, entry);
    }

    /// Joins and pushes a new entry onto the vec.
    pub fn push_join(&mut self, run: u64, value: u64) {
        self.push(self.join(run, value));
    }

    /// Inserts a new entry at the given index.
    pub fn insert(&mut self, index: usize, entry: u64) {
        if index == self.count {
            self.push(entry);
            return;
        }
        self.resize_count(self.count + 1);
        let entry_bits = self.entry_bits();
        let bit_index = entry_bits as usize * index;
        shift_left(&mut self.buffer[(bit_index / 8)..], entry_bits as usize, (bit_index % 8) as u8);
        self.set(index, entry);
    }

    /// Joins and inserts a new entry at the given index.
    pub fn insert_join(&mut self, index: usize, run: u64, value: u64) {
        self.insert(index, self.join(run, value));
    }

    /// Removes the entry at the given index.
    pub fn remove(&mut self, index: usize) {
        self.remove_many(index, 1);
    }

    /// Removes the given number of entries starting at the given index.
    pub fn remove_many(&mut self, index: usize, count: usize) {
        let entry_bits = self.entry_bits();
        let bit_index = entry_bits as usize * index;
        shift_right(&mut self.buffer[(bit_index / 8)..], entry_bits as usize * count, (bit_index % 8) as u8);
        self.resize_count(self.count - count);
    }

    /// Returns the entry at the given **logical** index.
    pub fn get_logical(&self, sums: &BitVec, index: u64) -> u64 {
        self.get(BitVec::binary_search_sums(sums, index).lookup_index())
    }

    /// Splits and returns the entry at the given **logical** index.    
    pub fn get_split_logical(&self, sums: &BitVec, index: u64) -> (u64, u64) {
        self.get_split(BitVec::binary_search_sums(sums, index).lookup_index())
    }

    /// Returns the run length at the given **logical** index.
    pub fn get_run_logical(&self, sums: &BitVec, index: u64) -> u64 {
        self.get_run(BitVec::binary_search_sums(sums, index).lookup_index())
    }

    /// Returns the value at the given **logical** index.
    pub fn get_value_logical(&self, sums: &BitVec, index: u64) -> u64 {
        self.get_value(BitVec::binary_search_sums(sums, index).lookup_index())
    }

    /// Returns the remaining length of the entry at the given **logical** index.
    pub fn get_remaining_logical(&self, sums: &BitVec, index: u64) -> u64 {
        let reg_index = BitVec::binary_search_sums(sums, index).lookup_index();
        sums.get(reg_index) - index
    }

    /// Returns the remaining length of the entry at the given **logical** index as well as the regular index.
    pub fn get_remaining_with_index_logical(&self, sums: &BitVec, index: u64) -> (usize, u64) {
        let reg_index = BitVec::binary_search_sums(sums, index).lookup_index();
        (reg_index, sums.get(reg_index) - index)
    }

    /// Sets entries starting at the given **logical** index with the given entry.
    pub fn set_logical(&mut self, sums: &mut BitVec, index: u64, entry: u64) {
        let (run, value) = self.split(entry);
        self.set_join_logical(sums, index, run, value);
    }

    // TODO: seemingly doesnt combine with entry to left atm
    /// Joins and sets entries starting at the given **logical** index with the given entry.
    pub fn set_join_logical(&mut self, sums: &mut BitVec, index: u64, run: u64, value: u64) {
        let regular_index = BitVec::binary_search_sums(sums, index).insertion_index();
        let sum = sums.get(regular_index);
        let (mid_run, mid_value) = self.get_split(regular_index);

        let mut set_run = run;
        let right_remaining = sum - index;
        if run < right_remaining {
            // Our run is smaller than the index we're setting at, skip if no changes occur or else reinsert the remainder.
            let right_run = right_remaining - run;
            if mid_value == value {
                // We dont actually need to change any values, we can exit early.
                return;
            }
            else {
                // Insert remaining part of replaced entry.
                self.insert_join(regular_index + 1, right_run, mid_value);
                sums.insert(regular_index + 1, sum);
            }
        }
        else {
            // Our run is larger than the index we're setting at, consume runs and decrement until we find a run larger than ours.
            let mut right_remove_remaining = run - right_remaining;
            let mut count = 0;
            while right_remove_remaining > 0 {
                let (discard_run, discard_value) = self.get_split(regular_index + 1 + count);
                if discard_run > right_remove_remaining {
                    if discard_value == value {
                        // Next entry matches our set value so we can remove it and increase the size we're setting.
                        count += 1;
                        set_run += discard_run - right_remove_remaining;
                    }
                    else {
                        // Insert remaining part of consumed entry.
                        self.set_run(regular_index + 1 + count, discard_run - right_remove_remaining);
                    }
                    break;
                }

                right_remove_remaining -= discard_run;
                count += 1;
            }
            // Remove everything with two buffer shifts.
            if count != 0 {
                self.remove_many(regular_index + 1, count);
                sums.remove_many(regular_index + 1, count);
            }
        }

        let previous_sum = sum - mid_run;
        if mid_run > right_remaining {
            // We're setting partway through an existing entry, merge with it if our values are equal or insert the remainder.
            let left_run = mid_run - right_remaining;
            if mid_value == value {
                // Left value matches so we can merge its length into our newly set value.
                self.set_run(regular_index, set_run + left_run);
                sums.set(regular_index, previous_sum + set_run + left_run);
            }
            else {
                // Set left side remainder length and insert our newly set entry. 
                self.set_run(regular_index, left_run);
                sums.set(regular_index, previous_sum + left_run);
                self.insert_join(regular_index + 1, set_run, value);
                sums.insert(regular_index + 1, previous_sum + left_run + set_run);
            }
        }
        else {
            // We're setting directly on another entry so we can just replace it.
            self.set_join(regular_index, set_run, value);
            sums.set(regular_index, previous_sum + set_run);
        }
    }

    /// Sets entries starting at the given **logical** index with the given entry and returns previous entries.
    pub fn replace_logical(&mut self, sums: &mut BitVec, index: u64, entry: u64) -> Vec<u64> {
        let (run, value) = self.split(entry);
        self.replace_join_logical(sums, index, run, value).into_iter().map(|(run, value)| self.join(run, value)).collect()
    }

    /// Joins and sets entries starting at the given **logical** index with the given entry and returns previous entries.
    pub fn replace_join_logical(&mut self, sums: &mut BitVec, index: u64, run: u64, value: u64) -> Vec<(u64, u64)> {
        let mut previous = Vec::with_capacity(1);

        let regular_index = BitVec::binary_search_sums(sums, index).insertion_index();
        let sum = sums.get(regular_index);
        let (mid_run, mid_value) = self.get_split(regular_index);

        let mut set_run = run;
        let right_remaining = sum - index;
        if run < right_remaining {
            // Our run is smaller than the index we're setting at, skip if no changes occur or else reinsert the remainder.
            let right_run = right_remaining - run;

            // Even though we may not actually change any values, we'll still need to say we did for any logic that depends on knowing the previous values. 
            previous.push((run, mid_value));
            
            if mid_value == value {
                // We dont actually need to change any values, we can exit early.
                return previous;
            }
            else {
                // Insert remaining part of replaced entry.
                self.insert_join(regular_index + 1, right_run, mid_value);
                sums.insert(regular_index + 1, sum);
            }
        }
        else {
            // Our run is larger than the index we're setting at, consume runs and decrement until we find a run larger than ours.
            let mut right_remove_remaining = run - right_remaining;
            let mut count = 0;
            while right_remove_remaining > 0 {
                let (discard_run, discard_value) = self.get_split(regular_index + 1 + count);
                if discard_run > right_remove_remaining {
                    if discard_value == value {
                        // Next entry matches our set value so we can remove it and increase the size we're setting.
                        count += 1;
                        set_run += discard_run - right_remove_remaining;
                    }
                    else {
                        // Insert remaining part of consumed entry.
                        self.set_run(regular_index + 1 + count, discard_run - right_remove_remaining);
                    }
                    previous.push((discard_value, right_remove_remaining));
                    break;
                }
                previous.push((discard_value, discard_run));
                
                right_remove_remaining -= discard_run;
                count += 1;
            }
            // Remove everything with two buffer shifts.
            if count != 0 {
                self.remove_many(regular_index + 1, count);
                sums.remove_many(regular_index + 1, count);
            }
        }

        let previous_sum = sum - mid_run;
        if mid_run > right_remaining {
            // We're setting partway through an existing entry, merge with it if our values are equal or insert the remainder.
            let left_run = mid_run - right_remaining;
            if mid_value == value {
                // Left value matches so we can merge its length into our newly set value.
                self.set_run(regular_index, set_run + left_run);
                sums.set(regular_index, previous_sum + set_run + left_run);
            }
            else {
                // Set left side remainder length and insert our newly set entry. 
                self.set_run(regular_index, left_run);
                sums.set(regular_index, previous_sum + left_run);
                previous.push((right_remaining, mid_value));

                self.insert_join(regular_index + 1, set_run, value);
                sums.insert(regular_index + 1, previous_sum + left_run + set_run);
            }
        }
        else {
            // We're setting directly on another entry so we can just replace it.
            self.set_join(regular_index, set_run, value);
            sums.set(regular_index, previous_sum + set_run);
        }

        debug_assert_eq!(previous.iter().map(|(run, _)| *run).sum::<u64>(), run);
        previous
    }

    /// Resizes the number of entries.
    pub fn resize_count(&mut self, new_count: usize) {
        self.buffer.resize((new_count * self.entry_bits() as usize).div_ceil(8), 0);
        self.count = new_count;
    } 

    /// Resizes the number of value bits per entry.
    pub fn resize_value_bits(&mut self, new_value_bits: NonZeroU8) {
        let new_entry_bits = self.run_bits.get() + new_value_bits.get();
        let new_buffer_len = (self.count * new_entry_bits as usize).div_ceil(8);

        if new_value_bits > self.value_bits {
            self.buffer.resize(new_buffer_len, 0);

            for i in (0..self.count).rev() {
                let (run, value) = self.get_split(i);
                let bit_index = new_entry_bits as usize * i;
                let mask = (1u64 << new_value_bits.get()) - 1;
                let entry = value & mask | (run << new_value_bits.get()) & !mask;
                write_buf(&mut self.buffer[(bit_index / 8)..], new_entry_bits, (bit_index % 8) as u8, entry);
            }
            
            self.value_bits = new_value_bits;
            return;
        }

        for i in 0..self.count {
            let (run, value) = self.get_split(i);
            let bit_index = new_entry_bits as usize * i;
            let mask = (1u64 << new_value_bits.get()) - 1;
            let entry = value & mask | (run << new_value_bits.get()) & !mask;
            write_buf(&mut self.buffer[(bit_index / 8)..], new_entry_bits, (bit_index % 8) as u8, entry);
        }

        self.buffer.truncate(new_buffer_len);
        self.value_bits = new_value_bits;
    }

    // TODO: impl resize_run_bits
}

impl Default for RunLengthBitVec {
    fn default() -> Self {
        Self { 
            run_bits: NonZeroU8::ONE, 
            value_bits: NonZeroU8::ONE, 
            buffer: Default::default(),
            count: 0,
        }
    }
}

impl IntoIterator for RunLengthBitVec {
    type Item = u64;
    type IntoIter = RunLengthBitVecIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        RunLengthBitVecIntoIter {
            bitvec: self,
            index: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunLengthBitVecIter<'a> {
    bitvec: &'a RunLengthBitVec,
    index: usize,
}

impl<'a> RunLengthBitVecIter<'a> {
    /// Returns this iterator but with all returned entries split.
    pub fn split(self) -> RunLengthBitVecSplitIter<'a> {
        self.into()
    }
}

impl Iterator for RunLengthBitVecIter<'_> {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.bitvec.count() {
            return None;
        }
        let out = Some(self.bitvec.get(self.index));
        self.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.index, Some(self.bitvec.count()))
    }
}

impl<'a> From<RunLengthBitVecSplitIter<'a>> for RunLengthBitVecIter<'a> {
    fn from(value: RunLengthBitVecSplitIter<'a>) -> Self {
        value.inner
    }
}

#[derive(Clone, Debug)]
pub struct RunLengthBitVecIntoIter {
    bitvec: RunLengthBitVec,
    index: usize,
}

impl RunLengthBitVecIntoIter {
    /// Returns this iterator but with all returned entries split.
    pub fn split(self) -> RunLengthBitVecSplitIntoIter {
        self.into()
    }
}

impl Iterator for RunLengthBitVecIntoIter {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.bitvec.count() {
            return None;
        }
        let out = Some(self.bitvec.get(self.index));
        self.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.index, Some(self.bitvec.count()))
    }
}

impl From<RunLengthBitVecSplitIntoIter> for RunLengthBitVecIntoIter {
    fn from(value: RunLengthBitVecSplitIntoIter) -> Self {
        value.inner
    }
}

#[derive(Clone, Debug)]
pub struct RunLengthBitVecSplitIter<'a> {
    inner: RunLengthBitVecIter<'a>,
}

impl<'a> RunLengthBitVecSplitIter<'a> {
    /// Returns this iterator but without all returned entries being split.
    pub fn join(self) -> RunLengthBitVecIter<'a> {
        self.into()
    }
}

impl Iterator for RunLengthBitVecSplitIter<'_> {
    type Item = (u64, u64);

    fn next(&mut self) -> Option<Self::Item> {
        if self.inner.index >= self.inner.bitvec.count() {
            return None;
        }
        let out = Some(self.inner.bitvec.get_split(self.inner.index));
        self.inner.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<'a> From<RunLengthBitVecIter<'a>> for RunLengthBitVecSplitIter<'a> {
    fn from(value: RunLengthBitVecIter<'a>) -> Self {
        Self { inner: value }
    }
}

#[derive(Clone, Debug)]
pub struct RunLengthBitVecSplitIntoIter {
    inner: RunLengthBitVecIntoIter,
}

impl RunLengthBitVecSplitIntoIter {
    /// Returns this iterator but without all returned entries being split.
    pub fn join(self) -> RunLengthBitVecIntoIter {
        self.into()
    }
}

impl Iterator for RunLengthBitVecSplitIntoIter {
    type Item = (u64, u64);

    fn next(&mut self) -> Option<Self::Item> {
        if self.inner.index >= self.inner.bitvec.count() {
            return None;
        }
        let out = Some(self.inner.bitvec.get_split(self.inner.index));
        self.inner.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl From<RunLengthBitVecIntoIter> for RunLengthBitVecSplitIntoIter {
    fn from(value: RunLengthBitVecIntoIter) -> Self {
        Self { inner: value }
    }
}

/// Vector capable of storing arbitrarily sized data without any padding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BitVec {
    /// Number of bits to use per entry.
    bits: NonZeroU8,
    /// Buffer to actually put stuff in.
    buffer: Vec<u8>,
    /// Number of entries.
    count: usize,
}

impl BitVec {
    /// Creates a new [`BitVec`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new [`BitVec`] with the given bit and entry counts.
    pub fn new_sized(bits: NonZeroU8, count: usize) -> Self {
        if count == 0 {
            return Self {
                bits,
                buffer: Vec::new(),
                count,
            };
        }
        Self {
            bits,
            buffer: vec![0; (bits.get() as usize * count).div_ceil(8)],
            count,
        }
    }

    /// Returns a set of sum lengths for this.
    pub fn as_sum_lengths(&self) -> Self {
        if self.empty() {
            return Self::new();
        }

        let max_bits = NonZeroU8::new((usize::BITS - self.count.saturating_mul(1 << self.bits.get()).leading_zeros()) as u8).unwrap();
        let mut sums = self.as_sum_lengths_sized(max_bits);
        let req_bits = (u64::BITS - sums.get(sums.count - 1).leading_zeros()) as u8;
        if req_bits != max_bits.get() {
            sums.resize_bits(NonZeroU8::new(req_bits).unwrap_or(NonZeroU8::ONE));
        }
        sums
    }
    
    /// Returns a set of sum lengths for this with the given number of bits.
    /// 
    /// If `bits` is less than the number of bits required for the total sum, this will be malformed.
    pub fn as_sum_lengths_sized(&self, bits: NonZeroU8) -> Self {
        if self.empty() {
            return Self::new_sized(bits, 0);
        }
        
        let mut sums = Self::new_sized(bits, self.count);
        let mut sum = 0;
        for i in 0..self.count {
            sum += self.get(i);
            sums.set(i, sum);
        }
        sums
    }

    /// True if `count` is `0`.
    pub fn empty(&self) -> bool {
        self.count == 0
    }

    /// Number of entries.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Number of bits.
    pub fn bits(&self) -> NonZeroU8 {
        self.bits
    }

    /// Returns an iterator over all elements in this [`BitVec`].
    pub fn iter(&self) -> BitVecIter<'_> {
        BitVecIter { bitvec: self, index: 0 }
    }

    /// Returns the entry at the given index.
    pub fn get(&self, index: usize) -> u64 {
        let bit_index = self.bits.get() as usize * index;
        read_buf(&self.buffer[(bit_index / 8)..], self.bits.get(), (bit_index % 8) as u8)
    }

    /// Sets the entry at the given index.
    pub fn set(&mut self, index: usize, entry: u64) {
        let bit_index = self.bits.get() as usize * index;
        write_buf(&mut self.buffer[(bit_index / 8)..], self.bits.get(), (bit_index % 8) as u8, entry & ((1 << self.bits.get()) - 1));
    }

    /// Sets the entry at the given index and returns the previous value.
    pub fn replace(&mut self, index: usize, entry: u64) -> u64 {
        let entry_bits = self.bits.get();
        let bit_index = entry_bits as usize * index;

        let buf_index = bit_index / 8;
        let bit_offset = (bit_index % 8) as u8;
        let previous = read_buf(&self.buffer[buf_index..], self.bits.get(), bit_offset);
        write_buf(&mut self.buffer[buf_index..], self.bits.get(), bit_offset, entry & ((1 << self.bits.get()) - 1));
        previous
    }

    /// Pushes a new entry onto the vec.
    pub fn push(&mut self, entry: u64) {
        self.resize_count(self.count + 1);
        self.set(self.count - 1, entry);
    }

    /// Inserts a new entry at the given index.
    pub fn insert(&mut self, index: usize, entry: u64) {
        if index == self.count {
            self.push(entry);
            return;
        }
        self.resize_count(self.count + 1);
        let bit_index = self.bits.get() as usize * index;
        shift_left(&mut self.buffer[(bit_index / 8)..], self.bits.get() as usize, (bit_index % 8) as u8);
        self.set(index, entry);
    }

    /// Removes the entry at the given index.
    pub fn remove(&mut self, index: usize) {
        self.remove_many(index, 1);
    }

    /// Removes the given number of entries starting at the given index.
    pub fn remove_many(&mut self, index: usize, count: usize) {
        let bit_index = self.bits.get() as usize * index;
        shift_right(&mut self.buffer[(bit_index / 8)..], self.bits.get() as usize * count, (bit_index % 8) as u8);
        self.resize_count(self.count - count);
    }

    /// Resizes the number of bits per entry.
    pub fn resize_bits(&mut self, new_bits: NonZeroU8) {
        let new_len = (self.count * new_bits.get() as usize).div_ceil(8);
        if new_bits > self.bits {
            self.buffer.resize(new_len, 0);

            for i in (0..self.count).rev() {
                let entry = self.get(i);
                let new_bit_index = new_bits.get() as usize * i;
                write_buf(&mut self.buffer[(new_bit_index / 8)..], new_bits.get(), (new_bit_index % 8) as u8, entry);
            }

            self.bits = new_bits;
            return;
        }

        for i in 0..self.count {
            let entry = self.get(i);
            let new_bit_index = new_bits.get() as usize * i;
            write_buf(&mut self.buffer[(new_bit_index / 8)..], new_bits.get(), (new_bit_index % 8) as u8, entry);
        }
        self.buffer.truncate(new_len);
        self.bits = new_bits;
    }

    /// Resizes the number of entries.
    pub fn resize_count(&mut self, new_count: usize) {
        self.buffer.resize((new_count * self.bits.get() as usize).div_ceil(8), 0);
        self.count = new_count;
    } 

    /// Runs a binary search to find a specific length within a set of sum lengths.
    /// 
    /// # Panics
    /// 
    /// If `count` is `0`.
    pub fn binary_search_sums(sums: &Self, target: u64) -> SumSearchResult {
        let mut count = sums.count;
        if count == 0 {
            panic!("Expected at least one entry for binary search");
        }

        let mut base = 0;
        while count > 1 {
            let half = count / 2;
            let mid = base + half;
            let cmp = sums.get(mid).cmp(&target);
            base = std::hint::select_unpredictable(cmp == Ordering::Greater, base, mid);
            count -= half;
        }

        SumSearchResult { index: base, ordering: sums.get(base).cmp(&target) }
    }
}

impl Default for BitVec {
    fn default() -> Self {
        Self { 
            bits: NonZeroU8::ONE, 
            buffer: Default::default(), 
            count: 0, 
        }
    }
}

impl IntoIterator for BitVec {
    type Item = u64;
    type IntoIter = BitVecIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        BitVecIntoIter {
            bitvec: self,
            index: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BitVecIter<'a> {
    bitvec: &'a BitVec,
    index: usize,
}

impl Iterator for BitVecIter<'_> {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.bitvec.count() {
            return None;
        }
        let out = Some(self.bitvec.get(self.index));
        self.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.index, Some(self.bitvec.count()))
    }
}

#[derive(Clone, Debug)]
pub struct BitVecIntoIter {
    bitvec: BitVec,
    index: usize,
}

impl Iterator for BitVecIntoIter {
    type Item = u64;

    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.bitvec.count() {
            return None;
        }
        let out = Some(self.bitvec.get(self.index));
        self.index += 1;
        out
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.index, Some(self.bitvec.count()))
    }
}

/// Result of running [`BitVec::binary_search_sums`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SumSearchResult {
    /// Resulting index.
    pub index: usize,
    /// Ordering of `index` relative to the target index.
    pub ordering: Ordering,
}

impl SumSearchResult {
    /// Where the searched index lies.
    /// 
    /// Ex. when getting index `4` from `[4, 10, 15]` this will return `1`.
    pub fn lookup_index(self) -> usize {
        self.index + (self.ordering != Ordering::Greater) as usize
    }

    /// Returns the index to use for insertions at the index used for the search.
    /// 
    /// Ex. when getting index `4` from `[4, 10, 15]` this will return `0`.
    pub fn insertion_index(self) -> usize {
        self.index + (self.ordering == Ordering::Less) as usize
    }
}

/// Writes the given number of bits from the given value at a bit offset within a buffer slice.
/// 
/// This does not mask `value` to the given number of bits, that must be handled before calling.
/// 
/// # Panics
/// 
/// - `bits > 56`.
/// - `offset >= 8`.
/// - `(bits + offset - 1) / 8 >= buffer.len()`.
pub fn write_buf(mut buffer: &mut [u8], bits: u8, offset: u8, value: u64) {
    debug_assert!(bits <= 56);
    debug_assert!(offset < 8);
    debug_assert!(((bits + offset - 1) as usize / 8) < buffer.len());
    
    let offset_mask = (1 << offset) - 1;
    let trailing_mask = if !(bits + offset).is_multiple_of(8) { !((1 << ((bits + offset) % 8)) - 1) } else { 0 };
    let end_byte_index = (bits + offset - 1) as usize / 8;
    let write = 
    value << offset |
    (buffer[0] & offset_mask) as u64 | 
    ((buffer[end_byte_index] & trailing_mask) as u64) << (end_byte_index * 8);
    let _ = buffer.write_all(&write.to_le_bytes()[..=end_byte_index]);
}

/// Reads the given number of bits from the given buffer slice with a bit offset.
/// 
/// # Panics
/// 
/// - `bits > 56`.
/// - `offset >= 8`.
/// - `(bits + offset - 1) / 8 >= buffer.len()`
pub fn read_buf(buffer: &[u8], bits: u8, offset: u8) -> u64 {
    debug_assert!(bits <= 56);
    debug_assert!(offset < 8);
    debug_assert!(((bits + offset - 1) as usize / 8) < buffer.len());

    let end_byte_index = (bits + offset - 1) as usize / 8;
    let bits_mask = (1 << bits) - 1;
    let mut read = [0;8];
    read[..=end_byte_index].copy_from_slice(&buffer[..=end_byte_index]);
    u64::from_le_bytes(read) >> offset & bits_mask
}

// TODO: this probably panics if shift is too large relative to the buffer slice, test here
/// Shifts all bits within the given buffer left by the given shift, ignoring bits before `offset`.
/// 
/// # Panics
/// 
/// - `offset >= 8`.
pub fn shift_left(buffer: &mut [u8], shift: usize, offset: u8) {
    debug_assert!(offset < 8);

    let byte_shift = shift / 8;
    let bit_shift = shift % 8;
    let offset_mask = (1u8 << offset) - 1;
    let offset_bits = buffer[0] & offset_mask;
    buffer[0] &= !offset_mask;
    
    if byte_shift > 0 {
        for i in (byte_shift..buffer.len()).rev() {
            buffer[i] = buffer[i - byte_shift];
        }
        buffer[..byte_shift].fill(0);
    }

    if bit_shift > 0 {
        let inverse_bit_shift = 8 - bit_shift;
        let mut carry = 0;
        for byte in buffer.iter_mut() {
            let next = *byte & !((1 << inverse_bit_shift) - 1) as u8;
            *byte = *byte << bit_shift | (carry >> inverse_bit_shift);
            carry = next;
        }
    }
    
    buffer[0] |= offset_bits;
}

/// Shifts all bits within the given buffer right by the given shift, ignoring bits before `offset`.
/// 
/// # Panics
/// 
/// - `offset >= 8`.
pub fn shift_right(buffer: &mut [u8], shift: usize, offset: u8) {
    let byte_shift = shift / 8;
    let bit_shift = shift % 8;
    let offset_mask = (1u8 << offset) - 1;
    let offset_bits = buffer[0] & offset_mask;

    if byte_shift > 0 {
        let end_byte = buffer.len() - byte_shift;
        for i in 0..end_byte {
            buffer[i] = buffer[i + byte_shift];
        }
        buffer[end_byte..].fill(0);
    }
    
    if bit_shift > 0 {
        let mut carry = 0;
        for byte in buffer.iter_mut().rev() {
            let next = *byte & ((1 << bit_shift) - 1) as u8;
            *byte = *byte >> bit_shift | carry;
            carry = next << (8 - bit_shift);
        }
    }

    buffer[0] = (buffer[0] & !offset_mask) | offset_bits;
}