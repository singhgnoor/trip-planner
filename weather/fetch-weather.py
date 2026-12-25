import requests

if __name__ == '__main__':
    params = {
        "latitude" : "32.24",
        "longitude" : "77.19",
        "hourly" : ["temperature_2m", "apparent_temperature", "relative_humidity_2m", "precipitation_probability", "precipitation", "snowfall", "weather_code", "wind_gusts_10m", "visibility", "uv_index"],
        "timezone" : "auto",
        "forecast_days" : 10,
    }
    response = requests.get("https://api.open-meteo.com/v1/forecast", params=params)
    print(response.json())