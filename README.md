# amtrak-gtfs-rt
Decrypts Amtrak's GTFS-RT

Pass a valid Amtrak schedule loaded with `gtfs-rapide` to the conversion functions. Keep stop times enabled for trip matching; shapes are not used by the converter.

**Migration:** the public schedule parameter is now `gtfs_rapide::Gtfs` (also re-exported as `amtrak_gtfs_rt::Gtfs`), rather than `gtfs_structures::Gtfs`. Downstream callers should use `gtfs-rapide = "0.0.2"` and load their schedule with `gtfs_rapide::GtfsReader`.

Here's an example of some working code!

The latest version of prost should be used along with the `gtfs-realtime` crate library.

```rust 
extern crate amtrak_gtfs_rt;

use prost::Message;
use amtrak_gtfs_rt::GtfsReader;

#[tokio::main]
async fn main() {
    let gtfs = GtfsReader::default()
        .read_shapes(false)
        .read_from_url_async("https://github.com/catenarytransit/amtrak-schedule-fixer/releases/download/latest/amtrak-gtfs-noshapes-fixed.zip")
    .await
    .unwrap();

    let client = reqwest::Client::new();
    loop {
        let amtrak_gtfs_rt = amtrak_gtfs_rt::fetch_amtrak_gtfs_rt(&gtfs, &client).await.unwrap();

        //extract the binary data
        let vehicle_data = amtrak_gtfs_rt.vehicle_positions.encode_to_vec();
        let trip_data = amtrak_gtfs_rt.trip_updates.encode_to_vec();

        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
```

This software package decrypts the Amtrak track-a-train json data and performs lookups of trip information in the GTFS schedule to match each vehicle with it's route_id and trip_id.

Pull requests are welcome!

## Capital Corridor Exception
Note that the Metropolitan Transportation Commission also publishes Capital Corridor in their own feed.
https://511.org/open-data/transit provides Capital Corridor as "CC". This data refreshes more often (and is closer in location & time), and shows locomotive numbers.
For this reason, you may wish to remove Capital Corridor from this feed.
Thus, we've included a function `filter_capital_corridor()` which takes in any `gtfs_rt::FeedMessage` and removes CC vehicles and trips.

## San Joaquins update 2025 Feb

Amtrak no longer publishes San Joaquins together with all the other GTFS feeds. However, the trip ids are the same as the train number and the route ID is `GR`, and thus, this realtime feed is intended to work with both GTFS files.


### Test functions for amtrak alerts
`cargo test --package amtrak-gtfs-rt --lib -- amtrak_alerts::tests::test_generate_alerts_feed_real --nocapture`