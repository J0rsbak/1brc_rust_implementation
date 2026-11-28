extern crate libc;

use core::f64;
use std::{
    collections::{hash_map::Entry, HashMap},
    fs::File,
    io::Write,
    os::fd::AsRawFd,
    sync::mpsc,
    thread,
};
#[derive(Clone)]
struct FileWrapper<'a> {
    slice: &'a [u8],
    len: usize,
}
impl FileWrapper<'_> {
    fn setup_mmap(str: &str) -> std::io::Result<FileWrapper> {
        let file = File::open(str)?;
        let metadata = File::metadata(&file);
        let size = metadata.unwrap().len();
        let fd = file.as_raw_fd();
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size as usize,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        let ptr = unsafe { std::slice::from_raw_parts(ptr as *mut u8, size as usize) };
        Ok(FileWrapper {
            slice: ptr,
            len: size as usize,
        })
    }
}

fn print_results(hashmap: HashMap<&str, (i64, i64, i64, i64)>) -> std::io::Result<()> {
    let hashmap: HashMap<_, _> = hashmap.into_iter().collect();

    let mut keys: Vec<_> = hashmap.keys().collect();
    keys.sort();

    let mut file = File::create("output.txt")?;
    let _ = write!(file, "{{");
    for i in 0..keys.len() - 1 {
        let v = hashmap.get(keys[i]).unwrap();
        let _ = write!(
            file,
            "{}={:?}/{:?}/{:?}, ",
            keys[i],
            (v.1 as f64) / 10.0,
            (v.2 as f64 / v.3 as f64).round() / 10.0,
            (v.0 as f64) / 10.0
        );
    }
    let v = hashmap.get(keys[keys.len() - 1]).unwrap();
    let _ = write!(
        file,
        "{}={}/{}/{}",
        keys[keys.len() - 1],
        (v.1 as f64) / 10.0,
        (v.2 as f64 / v.3 as f64).round() / 10.0,
        (v.0 as f64) / 10.0
    );

    let _ = writeln!(file, "}}");
    Ok(())
}
fn find_next_offset(begin: usize, f: &FileWrapper) -> usize {
    let mut i = begin;

    while i < f.len && f.slice[i] != 0x0A {
        i += 1;
    }

    if i < f.len {
        i + 1
    } else {
        f.len
    }
}
fn run<'a>(start: usize, end: usize, f: FileWrapper<'a>) -> HashMap<&'a str, (i64, i64, i64, i64)> {
    let mut curr_ptr: usize = start;
    let mut push: (&str, i64) = ("", 0);
    let mut hashmap = HashMap::new();
    for i in start..end {
        if f.slice[i] == 0x3B {
            push.0 = std::str::from_utf8(&f.slice[curr_ptr..i]).unwrap();
            curr_ptr = i + 1;
            continue;
        }
        if f.slice[i] == 0x0A {
            let str = std::str::from_utf8(&f.slice[curr_ptr..i]).unwrap();
            push.1 = (str.parse::<f64>().unwrap() * 10.0) as i64;
            curr_ptr = i + 1;
            match hashmap.entry(push.0) {
                Entry::Vacant(entry) => {
                    entry.insert((push.1, push.1, push.1, 1));
                }
                Entry::Occupied(mut entry) => {
                    let entry = entry.get_mut();
                    entry.0 = <i64>::max(entry.0, push.1);
                    entry.1 = <i64>::min(entry.1, push.1);
                    entry.3 += 1;
                    entry.2 += push.1;
                }
            }
        }
    }
    hashmap
}
fn merge<'a>(
    old: &mut HashMap<&'a str, (i64, i64, i64, i64)>,
    new: HashMap<&'a str, (i64, i64, i64, i64)>,
) {
    let vec: Vec<_> = new.keys().collect();

    for key in vec {
        if !old.contains_key(key) {
            old.insert(key, *new.get(key).unwrap());
        } else {
            let v_old = old.get_mut(key).unwrap();
            let v_new = new.get(key).unwrap();

            v_old.0 = <i64>::max(v_old.0, v_new.0);
            v_old.1 = <i64>::min(v_old.1, v_new.1);
            v_old.2 += v_new.2;
            v_old.3 += v_new.3;
        }
    }
}
fn main() -> std::io::Result<()> {
    let f = FileWrapper::setup_mmap("../1brc/measurements.txt")?;

    let parallelism = usize::from(thread::available_parallelism()?);

    let mut offsets = Vec::new();
    offsets.push(0);
    let mut last_offset = 0;
    for i in (1..parallelism).rev() {
        let next_offset = find_next_offset(last_offset + f.len / i, &f);
        offsets.push(next_offset);
        last_offset = next_offset;
    }
    offsets.push(f.len);
    let (tx, rx) = mpsc::channel();
    let mut i = 0;
    thread::scope(|s| {
        for offset in offsets.windows(2) {
            let tx = tx.clone();

            let begin = offset[0];

            let end = if offset[1] == f.len {
                f.len
            } else {
                offset[1] - 1
            };

            i += 1;
            let value = f.clone();

            s.spawn(move || {
                let result = run(begin, end, value);
                tx.send(result).unwrap();
            });
        }
    });
    drop(tx);
    let mut hashmap = HashMap::new();
    for map in rx {
        merge(&mut hashmap, map);
    }
    print_results(hashmap)
}
