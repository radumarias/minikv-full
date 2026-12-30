//! Repairs a damaged store. It finds the last moment that is still sure: what the store held right after some write, and
//! which number that write had. Then it puts a file with that in the place of the damaged one.
//!
//! The records tell what the store held, because the checksum of each one covers everything before it. The number isn't in
//! them. It comes from the first record of the file (`Mark`), or from one of the two pages, and from there on each record is
//! one write more. An older version wrote no such first record. Then one more way is left: the records behind the damaged
//! one are counted, up to the end that a page names.

use crate::checksum::{before, checksum};
use crate::layout::{Mark, Next, Page, HEAD, MARK_LEN, START};
use crate::reading::{read, read_pages, whole_head, Window};
use crate::store::{Disk, Error, DATA, MAX_KEY, MAX_VALUE};
use std::io::ErrorKind;

/// The new file, as long as it has no other name. Nobody reads it.
pub(crate) const REPAIR: &str = "minikv.repair";
/// What was put aside has this name and a number.
pub(crate) const ASIDE: &str = "minikv.damaged-";
/// About as many bytes are copied or compared at once.
const PIECE: usize = 1 << 20;

/// Puts a file with the last sure moment in the place of the damaged one, which keeps a name of its own. Returns a line
/// for people. An error says that everything is as it was, or that the last step failed.
// rule: S21 v1, S22 v1
pub(crate) fn bring_back<D: Disk>(disk: &mut D, damage: &str) -> Result<String, Error> {
    let Some(moment) = last_sure_moment(disk)? else {
        let why = "It can't be repaired, because nobody can say for sure what the store was after some write, or which number that one had: \
what a compact has left is damaged, or too much else";
        return Err(Error::Damaged(format!("{damage}. {why}")));
    };
    take_away(disk)?;
    write_new(disk, &moment)?;
    let aside = put_aside(disk, &moment)?;
    disk.rename(REPAIR, DATA)?;
    disk.sync_folder()?;
    Ok(format!("{DATA} was damaged: {}. The damaged file is {aside} now", moment.lost))
}

fn take_away<D: Disk>(disk: &mut D) -> Result<(), Error> {
    if disk.len(REPAIR)?.is_some() {
        disk.remove(REPAIR)?;
    }
    Ok(())
}

/// Gives the damaged file a second name, makes that safe, and returns it. This comes right before the new file takes its place.
/// So a repair that is killed hardly ever leaves one file under two names, which somebody could take for two files.
// rule: S22 v1
fn put_aside<D: Disk>(disk: &mut D, moment: &Moment) -> Result<String, Error> {
    disk.sync(DATA)?;
    let mut n = 1u64;
    while !is_kept_as(disk, &format!("{ASIDE}{n}"), moment)? {
        n += 1;
    }
    disk.sync_folder()?;
    Ok(format!("{ASIDE}{n}"))
}

/// Whether the damaged file is there under this name now. If the name is free it gets it.
// rule: S22 v1
fn is_kept_as<D: Disk>(disk: &mut D, name: &str, moment: &Moment) -> Result<bool, Error> {
    if let Some(is_same) = is_same(disk, name)? {
        // Perhaps a repair was killed, or somebody made a copy, and that may not be safe yet.
        return if is_same { Ok(disk.sync(name).map(|()| true)?) } else { Ok(false) };
    }
    match disk.link(DATA, name) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::Unsupported => copy(disk, name, moment).map(|()| true),
        // Something is there that is no file, such as a name that leads nowhere.
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Whether the file with this name has the same bytes as the damaged one, or nothing if the name is free.
fn is_same<D: Disk>(disk: &D, name: &str) -> Result<Option<bool>, Error> {
    let compare = |len: u64| {
        let mut is_same = disk.len(DATA)? == Some(len);
        for at in (0..len).step_by(PIECE) {
            is_same = is_same && read(disk, DATA, at, PIECE)? == read(disk, name, at, PIECE)?;
        }
        Ok(is_same)
    };
    match disk.len(name).and_then(|len| len.map(compare).transpose()) {
        // A file that we may not read, or a folder.
        Err(e) if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::IsADirectory) => Ok(Some(false)),
        other => Ok(other?),
    }
}

/// For a disk on which a file has only one name. The copy gets its name when it is whole, and then the new file is written
/// again. Without room for both, the copy goes away.
// rule: S22 v1
fn copy<D: Disk>(disk: &mut D, aside: &str, moment: &Moment) -> Result<(), Error> {
    take_away(disk)?;
    let len = disk.len(DATA)?.unwrap_or(0);
    // The first one makes a file also if the damaged one is empty.
    let whole = |disk: &mut D| {
        disk.write(REPAIR, 0, &[])?;
        copy_bytes(disk, 0, len)?;
        Ok(disk.sync(REPAIR)?)
    };
    or_take_away(disk, whole)?;
    disk.rename(REPAIR, aside)?;
    write_new(disk, moment).inspect_err(|_| {
        // The damaged file is still in its place.
        let _ = disk.remove(aside);
    })
}

/// If this fails, perhaps because there is no room, what it has written goes away.
fn or_take_away<D: Disk>(disk: &mut D, write: impl FnOnce(&mut D) -> Result<(), Error>) -> Result<(), Error> {
    write(disk).inspect_err(|_| {
        let _ = take_away(disk);
    })
}

/// Copies these bytes of the damaged file to the same place in the other one.
fn copy_bytes<D: Disk>(disk: &mut D, from: u64, to: u64) -> Result<(), Error> {
    for at in (from..to).step_by(PIECE) {
        let bytes = read(disk, DATA, at, PIECE.min((to - at) as usize))?;
        disk.write(REPAIR, at, &bytes)?;
    }
    Ok(())
}

/// The new file: the records stay as they are, so it can be repaired once more if one of them gets damaged later.
// rule: S21 v1
fn write_new<D: Disk>(disk: &mut D, moment: &Moment) -> Result<(), Error> {
    let mark = moment.mark.as_deref().unwrap_or_default();
    or_take_away(disk, |disk| {
        disk.write(REPAIR, 0, &[moment.now.to_bytes(0), moment.now.to_bytes(1)].concat())?;
        disk.write(REPAIR, START, mark)?;
        copy_bytes(disk, START + mark.len() as u64, moment.now.end)?;
        Ok(disk.sync(REPAIR)?)
    })
}

/// The state to which a store can go back.
struct Moment {
    /// The number of its last write, where the records up to there end, and their checksum.
    now: Page,
    /// The first record, if it has to be written anew.
    mark: Option<Vec<u8>>,
    /// Which writes are gone, in words.
    lost: String,
}

/// Where a record ends, and what is known of it.
struct Point {
    end: u64,
    sum: u64,
    next: Next,
    /// It can be one that a compact wrote: a put that says nothing about the next record.
    from_compact: bool,
}

/// All records that follow each other without a mistake from some place on.
struct Walk {
    from: Point,
    points: Vec<Point>,
}

impl Walk {
    fn new<D: Disk>(disk: &D, from: u64, sum: u64, len: u64) -> Result<Walk, Error> {
        let mut window = Window::new(disk);
        let mut points = vec![];
        let (mut at, mut before) = (from, sum);
        while let Some(head) = whole_head(&mut window, at, len)? {
            if !window.show(at, head.len())?.is_some_and(|record| head.fits(before, record)) {
                break;
            }
            (at, before) = (at + head.len() as u64, head.sum());
            points.push(Point { end: at, sum: before, next: head.next(), from_compact: head.is_put() && head.next() == Next::Loose });
        }
        Ok(Walk { from: Point { end: from, sum, next: Next::None, from_compact: false }, points })
    }

    /// The place after so many records.
    fn at(&self, count: usize) -> &Point {
        count.checked_sub(1).map_or(&self.from, |n| &self.points[n])
    }

    /// After how many records it is there.
    fn find(&self, is_it: impl Fn(&Point) -> bool) -> Option<usize> {
        (0..=self.points.len()).find(|count| is_it(self.at(*count)))
    }

    fn find_page(&self, page: &Page) -> Option<usize> {
        self.find(|point| (point.end, point.sum) == (page.end, page.sum))
    }

    /// How many records there are without a batch that has no end.
    // rule: S16 v1
    fn whole(&self) -> usize {
        (0..=self.points.len()).rev().find(|count| self.at(*count).next != Next::Tied).unwrap_or(0)
    }
}

/// A place in a walk where the number is sure, and before which the state may never have been.
#[derive(Clone, Copy)]
struct Known {
    count: usize,
    number: u64,
}

/// The last moment that is sure, or nothing if there is none.
// rule: S21 v1
fn last_sure_moment<D: Disk>(disk: &D) -> Result<Option<Moment>, Error> {
    let Some(len) = disk.len(DATA)? else { return Ok(None) };
    let pages: Vec<Page> = read_pages(disk)?.into_iter().flatten().collect();
    let walk = Walk::new(disk, START, 0, len)?;
    if walk.points.is_empty() {
        if let Some((walk, known, mark)) = find_mark(disk, &pages, len)? {
            return Ok(moment(&walk, known, &pages, len, Some(mark)));
        }
    }
    Ok(known(disk, &walk, &pages)?.and_then(|known| moment(&walk, known, &pages, len, None)))
}

/// The first record says it for sure. If it says that more was there when the file was made than is whole now, nothing is.
// rule: S21 v1, S15 v4
fn known<D: Disk>(disk: &D, walk: &Walk, pages: &[Page]) -> Result<Option<Known>, Error> {
    if let Some(mark) = Mark::from_record(&read(disk, DATA, START, MARK_LEN)?) {
        return Ok(walk.find(|point| point.end == mark.end).map(|count| Known { count, number: mark.number }));
    }
    match known_from_pages(walk, pages) {
        None => count_behind(disk, walk, pages),
        known => Ok(known),
    }
}

/// The newest page whose end is on the walk.
fn known_from_pages(walk: &Walk, pages: &[Page]) -> Option<Known> {
    let found = pages.iter().filter_map(|page| walk.find_page(page).map(|count| Known { count, number: page.number }));
    found.max_by_key(|known| known.count)
}

fn moment(walk: &Walk, known: Known, pages: &[Page], len: u64, mark: Option<Vec<u8>>) -> Option<Moment> {
    let number = |count: usize| known.number.saturating_add((count - known.count) as u64);
    // Two things in the file that say different numbers: then nothing is sure.
    let fits = |page: &Page| walk.find_page(page).is_none_or(|count| count < known.count || number(count) == page.number);
    let whole = walk.whole();
    if whole < known.count || !pages.iter().all(fits) {
        return None;
    }
    let point = walk.at(whole);
    let now = Page { number: number(whole), end: point.end, sum: point.sum };
    Some(Moment { now, mark, lost: lost(now, pages, point.end < len) })
}

/// Says which writes are gone, as far as the pages tell. Both of them say it for sure. One alone doesn't, because the other
/// one can have been newer.
// rule: S21 v1
fn lost(now: Page, pages: &[Page], more: bool) -> String {
    let (first, last) = (now.number + 1, pages.iter().map(|page| page.number).max().unwrap_or(0));
    let are_sure = pages.len() == 2;
    let text = match last {
        _ if last > first => format!("the writes {first} to {last} are lost"),
        _ if last == first => format!("write {first} is lost"),
        _ if are_sure => "no write is lost".to_string(),
        _ if more => format!("what stood behind write {} is lost", now.number),
        _ => "no write that is in the file is lost".to_string(),
    };
    if are_sure {
        return text;
    }
    format!("{text}, and nobody can see any more whether there were others behind write {}", last.max(now.number))
}

/// The first record is damaged. If the ones behind it are whole, they and a page say what must have stood there, and the
/// checksum proves it.
// rule: S21 v1
fn find_mark<D: Disk>(disk: &D, pages: &[Page], len: u64) -> Result<Option<(Walk, Known, Vec<u8>)>, Error> {
    let from = START + MARK_LEN as u64;
    let first = whole_head(&mut Window::new(disk), from, len)?;
    let sum = match (first, pages.iter().find(|page| page.end == from)) {
        (_, Some(page)) => page.sum,
        (Some(head), None) => before(head.sum(), &read(disk, DATA, from + 8, head.len() - 8)?),
        _ => return Ok(None),
    };
    let walk = Walk::new(disk, from, sum, len)?;
    let Some(Known { count: at, number }) = known_from_pages(&walk, pages) else { return Ok(None) };
    let all = (0..=at).filter(|count| (at - count) as u64 <= number);
    let marks = all.map(|count| (count, Mark { number: number - (at - count) as u64, end: walk.at(count).end }));
    let right = marks.map(|(count, mark)| (count, mark, mark.to_record())).find(|(_, _, (_, own))| *own == sum);
    Ok(right.map(|(count, mark, (record, _))| (walk, Known { count, number: mark.number }, record)))
}

/// The number before the damaged record, in a file that an earlier version has made: the page behind it says one, and
/// the records between them are counted. That is right only if one record is damaged and no more. And nobody knows where
/// what a compact left ends there, so there has to be a record before the damaged one that no compact writes.
// rule: S21 v1, S15 v4
fn count_behind<D: Disk>(disk: &D, walk: &Walk, pages: &[Page]) -> Result<Option<Known>, Error> {
    let damaged = walk.at(walk.points.len());
    let Some(page) = pages.iter().filter(|page| page.end > damaged.end).min_by_key(|page| page.end) else { return Ok(None) };
    let Some(behind) = next_after_one(disk, damaged, page)? else { return Ok(None) };
    let is_reached = behind.points.last().unwrap_or(&behind.from).end == page.end;
    let all = (walk.points.len() + behind.points.len() + 1) as u64;
    let Some(dropped) = page.number.checked_sub(all).filter(|_| is_reached) else { return Ok(None) };
    let is_after_compact = match walk.points.is_empty() {
        false => walk.points.iter().any(|point| !point.from_compact),
        // Before the first write of all there was nothing, and nothing is sure.
        true => dropped == 0 && behind.points.first().is_none_or(|point| !point.from_compact),
    };
    let count = walk.whole();
    Ok(is_after_compact.then_some(Known { count, number: dropped + count as u64 }))
}

/// All records behind the damaged one, up to the end that the page names. The checksum of the next record proves that there
/// is only one between: it goes on from the damaged one, whose own checksum or whose other bytes have to be whole.
fn next_after_one<D: Disk>(disk: &D, damaged: &Point, page: &Page) -> Result<Option<Walk>, Error> {
    const LONGEST: usize = HEAD + 8 + MAX_KEY + MAX_VALUE;
    let room = (page.end - damaged.end).min(LONGEST as u64) as usize;
    let bytes = read(disk, DATA, damaged.end, room)?;
    let Some((own, rest)) = bytes.split_first_chunk::<8>() else { return Ok(None) };
    let own = u64::from_le_bytes(*own);
    let mut window = Window::new(disk);
    let mut sum = damaged.sum;
    for (n, byte) in rest.iter().enumerate() {
        sum = checksum(sum, &[*byte]);
        let at = damaged.end + n as u64 + 9;
        for right in [own, sum] {
            if goes_on(&mut window, at, right, page)? {
                return Walk::new(disk, at, right, page.end).map(Some);
            }
        }
    }
    Ok(None)
}

/// Whether a record begins here that goes on from this checksum, or the records end here with it.
fn goes_on<D: Disk>(window: &mut Window<D>, at: u64, sum: u64, page: &Page) -> Result<bool, Error> {
    if at == page.end {
        return Ok(sum == page.sum);
    }
    let Some(head) = whole_head(window, at, page.end)? else { return Ok(false) };
    Ok(window.show(at, head.len())?.is_some_and(|record: &[u8]| head.fits(sum, record)))
}
