use crate::buffer::ReadBuffer;
use crate::error::{Error, Result};

pub(super) fn parse(buf: &mut ReadBuffer) -> Result<()> {
    match buf.read_ub1()? {
        // Query cache invalidation and trace event carry no additional fields.
        1 | 3 => Ok(()),
        // Process identifier and optional MTS data.
        2 => {
            buf.skip_ub2()?;
            let _ = buf.read_bytes_with_length()?;
            Ok(())
        }
        // Session return information.
        4 => {
            buf.skip_ub2()?;
            buf.skip_ub1()?;
            let num_elements = buf.read_ub2()?;
            if num_elements > 0 {
                buf.skip_ub1()?;
                for _ in 0..num_elements {
                    let key_len = buf.read_ub2()?;
                    if key_len > 0 {
                        let _ = buf.read_bytes_with_length()?;
                    }

                    let value_len = buf.read_ub2()?;
                    if value_len > 0 {
                        let _ = buf.read_bytes_with_length()?;
                    }

                    buf.skip_ub2()?;
                }
            }
            buf.skip_ub4()?; // session flags
            buf.skip_ub4()?; // session id
            buf.skip_ub2()?; // serial number
            Ok(())
        }
        // SYNC carries session keyword/value pairs, including CURRENT_SCHEMA.
        5 => {
            buf.skip_ub2()?; // number of data types
            buf.skip_ub1()?; // data type payload length
            let num_pairs = buf.read_ub2()?;
            buf.skip_ub1()?; // keyword/value payload length

            for _ in 0..num_pairs {
                let text_len = buf.read_ub2()?;
                if text_len > 0 {
                    let _ = buf.read_bytes_with_length()?;
                }

                let binary_len = buf.read_ub2()?;
                if binary_len > 0 {
                    let _ = buf.read_bytes_with_length()?;
                }

                buf.skip_ub2()?; // keyword number
            }

            buf.skip_ub4()?; // overall flags
            Ok(())
        }
        // Logical transaction id.
        7 => {
            let _ = buf.read_bytes_with_length()?;
            Ok(())
        }
        // Application continuity replay context.
        8 => {
            buf.skip_ub2()?;
            buf.skip_ub1()?;
            buf.skip_ub4()?;
            buf.skip_ub4()?;
            buf.skip_ub1()?;
            let _ = buf.read_bytes_with_length()?;
            Ok(())
        }
        // Extended session synchronization.
        9 => {
            buf.skip_ub2()?;
            buf.skip_ub1()?;
            Ok(())
        }
        // Session signature.
        10 => {
            buf.skip_ub2()?;
            buf.skip_ub1()?;
            buf.skip_ub8()?;
            buf.skip_ub8()?;
            buf.skip_ub8()?;
            Ok(())
        }
        opcode => Err(Error::Protocol(format!(
            "Unsupported Oracle server piggyback opcode {opcode}"
        ))),
    }
}
