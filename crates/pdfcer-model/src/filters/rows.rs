//! Bounded-memory read of one stream's decoded bytes: [`RowReader`].
//!
//! The last stage of the `/Filter` chain is pulled a chunk at a time and
//! its `/Predictor` (ISO 32000-2 §7.4.4.4) is undone one row at a time, so
//! a consumer that folds the bytes as they arrive never holds the decoded
//! stream. Earlier stages are decoded whole under the ordinary ceiling.

use std::borrow::Cow;

use super::{CHUNK, FilterError, Pull, brotli, flate, lzw, predictor, runlength};
use crate::object::Dict;

/// Unfiltered stream bytes served through [`Pull`].
struct Plain<'a> {
    data: Cow<'a, [u8]>,
    pos: usize,
}

impl Pull for Plain<'_> {
    fn pull(&mut self, out: &mut Vec<u8>) -> Result<bool, FilterError> {
        let rest = self.data.get(self.pos..).unwrap_or(&[]);
        let take = rest.len().min(CHUNK);
        out.extend_from_slice(rest.get(..take).unwrap_or(&[]));
        self.pos += take;
        Ok(self.pos >= self.data.len())
    }
}

/// Reads a stream's decoded bytes in order, holding about one chunk and
/// two predictor rows whatever the decoded length.
///
/// No decoded-length ceiling applies: the caller bounds the read by asking
/// for exactly the bytes it expects. A predictor row cut short by the end
/// of the data is dropped, so a truncated stream yields its whole rows.
///
/// # Examples
///
/// ```
/// use pdfcer_model::filters::RowReader;
/// use pdfcer_model::object::Dict;
///
/// let dict = Dict::new(); // no /Filter: the raw bytes are the data
/// let mut reader = RowReader::new(&dict, b"abcdef")?.expect("streams");
/// let mut row = [0u8; 4];
/// assert_eq!(reader.read(&mut row)?, 4);
/// assert_eq!(&row, b"abcd");
/// assert_eq!(reader.read(&mut row)?, 2);
/// # Ok::<(), pdfcer_model::filters::FilterError>(())
/// ```
pub struct RowReader<'a> {
    pull: Box<dyn Pull + 'a>,
    params: Option<predictor::Params>,
    /// Bytes pulled from the last stage and not yet consumed.
    buf: Vec<u8>,
    pos: usize,
    ended: bool,
    /// The current un-predicted row, served from `row_pos`.
    row: Vec<u8>,
    row_pos: usize,
    prior: Vec<u8>,
}

impl std::fmt::Debug for RowReader<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RowReader")
            .field("params", &self.params)
            .field("ended", &self.ended)
            .finish_non_exhaustive()
    }
}

impl<'a> RowReader<'a> {
    /// Prepare to read `raw` (the stream's encoded bytes) per `dict`'s
    /// `/Filter` and `/DecodeParms`.
    ///
    /// `Ok(None)` when the last stage has no incremental decoder
    /// (`ASCIIHexDecode`, `ASCII85Decode`, or a filter this module does not
    /// know): such a stream can only be decoded whole.
    ///
    /// # Errors
    ///
    /// [`FilterError`] from parsing the chain or its predictor parameters,
    /// or from decoding the stages before the last.
    pub fn new(dict: &Dict, raw: &'a [u8]) -> Result<Option<Self>, FilterError> {
        let filters = super::filter_names(dict)?;
        let n = filters.len();
        let Some((last, _)) = filters.split_last() else {
            let plain = Plain {
                data: Cow::Borrowed(raw),
                pos: 0,
            };
            return Ok(Some(Self::over(Box::new(plain), None)));
        };
        let mut notes = super::FilterNotes::default();
        let input: Cow<'a, [u8]> = if n > 1 {
            Cow::Owned(super::decode_prefix(dict, raw, n - 1, &mut notes)?)
        } else {
            Cow::Borrowed(raw)
        };
        let parms = super::decode_parms_for(dict, n - 1, n);
        let pull: Box<dyn Pull + 'a> = match last.as_slice() {
            b"FlateDecode" | b"Fl" => Box::new(flate::Inflate::new(input)),
            b"BrotliDecode" => Box::new(brotli::Unbrotli::new(input)),
            b"LZWDecode" | b"LZW" => Box::new(lzw::Lzw::new(input, lzw::early_change(parms))),
            b"RunLengthDecode" | b"RL" => {
                return Ok(Some(Self::over(
                    Box::new(runlength::RunLength::new(input)),
                    None,
                )));
            }
            _ => return Ok(None),
        };
        Ok(Some(Self::over(pull, predictor::Params::from_dict(parms)?)))
    }

    fn over(pull: Box<dyn Pull + 'a>, params: Option<predictor::Params>) -> Self {
        Self {
            pull,
            params,
            buf: Vec::new(),
            pos: 0,
            ended: false,
            row: Vec::new(),
            row_pos: 0,
            prior: Vec::new(),
        }
    }

    /// Fill `out` with the next decoded bytes; the count is short only at
    /// the end of the data.
    ///
    /// # Errors
    ///
    /// [`FilterError`] when the stream is damaged part-way; bytes returned
    /// by earlier calls stand.
    pub fn read(&mut self, out: &mut [u8]) -> Result<usize, FilterError> {
        let mut done = 0;
        while done < out.len() {
            let rest = out.get_mut(done..).unwrap_or(&mut []);
            let took = match self.params {
                Some(params) => self.read_predicted(rest, params)?,
                None => self.read_plain(rest)?,
            };
            if took == 0 {
                break;
            }
            done += took;
        }
        Ok(done)
    }

    fn read_plain(&mut self, out: &mut [u8]) -> Result<usize, FilterError> {
        if !self.fill(1)? {
            return Ok(0);
        }
        let have = self.buf.get(self.pos..).unwrap_or(&[]);
        let take = have.len().min(out.len());
        if let (Some(dst), Some(src)) = (out.get_mut(..take), have.get(..take)) {
            dst.copy_from_slice(src);
        }
        self.pos += take;
        Ok(take)
    }

    fn read_predicted(
        &mut self,
        out: &mut [u8],
        params: predictor::Params,
    ) -> Result<usize, FilterError> {
        if self.row_pos >= self.row.len() && !self.next_row(params)? {
            return Ok(0);
        }
        let have = self.row.get(self.row_pos..).unwrap_or(&[]);
        let take = have.len().min(out.len());
        if let (Some(dst), Some(src)) = (out.get_mut(..take), have.get(..take)) {
            dst.copy_from_slice(src);
        }
        self.row_pos += take;
        Ok(take)
    }

    /// Un-predict the next row into `self.row`; `false` at the end.
    fn next_row(&mut self, params: predictor::Params) -> Result<bool, FilterError> {
        let row_len = params.row_data_bytes();
        if row_len == 0 {
            return Err(FilterError::RaggedRows);
        }
        let png = params.predictor >= 10;
        let coded = row_len.saturating_add(usize::from(png));
        if !self.fill(coded)? {
            return Ok(false);
        }
        std::mem::swap(&mut self.row, &mut self.prior);
        self.prior.resize(row_len, 0);
        let src = self.buf.get(self.pos..self.pos + coded).unwrap_or(&[]);
        let (tag, data) = if png {
            src.split_first().ok_or(FilterError::RaggedRows)?
        } else {
            (&0, src)
        };
        self.row.clear();
        self.row.extend_from_slice(data);
        if png {
            predictor::unfilter_png_row(*tag, &mut self.row, &self.prior, params.bpp())?;
        } else {
            let row = std::mem::take(&mut self.row);
            self.row = predictor::unpredict_tiff(row, &params, &super::never_cancelled)?;
        }
        self.pos += coded;
        self.row_pos = 0;
        Ok(true)
    }

    /// Hold at least `need` unconsumed bytes in `buf`; `false` when the
    /// stream ends first.
    fn fill(&mut self, need: usize) -> Result<bool, FilterError> {
        while self.buf.len() - self.pos < need {
            if self.ended {
                return Ok(false);
            }
            if self.pos > 0 {
                self.buf.drain(..self.pos);
                self.pos = 0;
            }
            self.ended = self.pull.pull(&mut self.buf)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::object::{Name, Object};

    fn dict(filter: &str, parms: &[(&[u8], i64)]) -> Dict {
        let mut d = Dict::new();
        d.insert(
            Name::from(b"Filter".as_slice()),
            Object::Name(Name::from(filter.as_bytes())),
        );
        if !parms.is_empty() {
            let mut p = Dict::new();
            for (k, v) in parms {
                p.insert(Name::from(*k), Object::Integer(*v));
            }
            d.insert(Name::from(b"DecodeParms".as_slice()), Object::Dict(p));
        }
        d
    }

    fn read_in_pieces(d: &Dict, raw: &[u8], piece: usize) -> Vec<u8> {
        let mut reader = RowReader::new(d, raw).unwrap().unwrap();
        let mut out = Vec::new();
        let mut buf = vec![0u8; piece];
        loop {
            let n = reader.read(&mut buf).unwrap();
            out.extend_from_slice(&buf[..n]);
            if n < piece {
                return out;
            }
        }
    }

    fn samples(len: usize) -> Vec<u8> {
        (0..len as u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect()
    }

    #[test]
    fn predicted_rows_match_the_whole_decode_at_any_read_size() {
        // 3 x 8-bit components, 700 columns: rows of 2100 bytes, several
        // chunks' worth so rows straddle pulls.
        let (columns, rows) = (700usize, 120usize);
        let plain = samples(columns * 3 * rows);
        for predictor in [2i64, 15] {
            let parms: [(&[u8], i64); 3] = [
                (b"Predictor", predictor),
                (b"Colors", 3),
                (b"Columns", columns as i64),
            ];
            let d = dict("FlateDecode", &parms);
            let p = predictor::Params::from_dict(super::super::decode_parms_for(&d, 0, 1))
                .unwrap()
                .unwrap();
            let coded = if predictor == 15 {
                predictor::predict_png(&plain, &p).unwrap()
            } else {
                let mut c = plain.clone();
                for row in c.chunks_exact_mut(columns * 3) {
                    for x in (3..row.len()).rev() {
                        row[x] = row[x].wrapping_sub(row[x - 3]);
                    }
                }
                c
            };
            let enc = flate::encode(&coded);
            assert_eq!(super::super::decode_stream(&d, &enc).unwrap(), plain);
            for piece in [1usize, 2100, 4096, 70_001] {
                assert_eq!(
                    read_in_pieces(&d, &enc, piece),
                    plain,
                    "{predictor} {piece}"
                );
            }
        }
    }

    #[test]
    fn unpredicted_chains_stream_and_ascii_last_does_not() {
        let plain = samples(200_000);
        let d = dict("RunLengthDecode", &[]);
        assert_eq!(read_in_pieces(&d, &runlength::encode(&plain), 999), plain);
        assert_eq!(read_in_pieces(&Dict::new(), &plain, 999), plain);
        assert!(
            RowReader::new(&dict("ASCIIHexDecode", &[]), b"00>")
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_truncated_predicted_stream_yields_its_whole_rows() {
        let parms: [(&[u8], i64); 2] = [(b"Predictor", 12), (b"Columns", 10)];
        let d = dict("LZWDecode", &parms);
        // Three "Up" rows and half of a fourth.
        let mut coded = Vec::new();
        for _ in 0..3 {
            coded.push(2);
            coded.extend_from_slice(&[1; 10]);
        }
        coded.extend_from_slice(&[2, 1, 1, 1, 1]);
        let enc = lzw::encode(&coded).unwrap();
        let got = read_in_pieces(&d, &enc, 7);
        let want: Vec<u8> = [1u8, 2, 3].iter().flat_map(|&v| [v; 10]).collect();
        assert_eq!(got, want);
    }
}
