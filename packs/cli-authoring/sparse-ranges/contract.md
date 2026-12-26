size is the integer file length in bytes from 0 to 1,000,000,000. block is an integer width from 1 to 1,000,000,000. Each of wanted and cached contains at most 128 unsorted pairs [start, end], including duplicates. Offsets are integers of magnitude at most 1,000,000,000 with start at most end. Ranges include start and exclude end. The clipped requests together touch at most 4,096 blocks.

Clip both lists to [0, size) and ignore empty spans. Read exactly the union of wanted bytes minus the union of cached bytes. Never fetch a cached or unrequested byte. Device blocks start at zero and every multiple of block. A read may end at a boundary but cannot cross it.

Return sorted [start, end] pairs with the same exclusive end convention. Within each block emit one pair per maximal continuous run of missing requested bytes. Adjacent portions of the same block must combine. Emit no duplicates or empty reads. Return [] if nothing remains.
