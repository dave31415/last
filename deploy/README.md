# Theo on the development server

`theo.service` runs the new Theo as a service: the release build of the host, the library in `data/`, its state in `state/`, the original Theo's built front end from `/home/ubuntu/code/theology/web/dist`, and the original's instructions for the agent from `/home/ubuntu/code/theology/study/CLAUDE.md`. Both are read in place; nothing of the original is changed or copied. It listens on the server itself only, port 8088.

Install or reinstall (needs approval):

```
sudo /home/ubuntu/code/last/deploy/install.sh
```

After a change to the code, build and restart:

```
cd systems/theo/adapters && cargo build --release -p theo_host
sudo systemctl restart theo
```

To use it from a laptop, forward the port (the server must be running), then open http://127.0.0.1:8088:

```
aws ssm start-session --target INSTANCE_ID --profile personal --region us-east-1 --document-name AWS-StartPortForwardingSession --parameters portNumber=8088,localPortNumber=8088
```

In a new Theo, open http://127.0.0.1:8088/api/setup first, once, to make the owner's account.

The service does not keep the server awake: it sleeps after 45 quiet minutes as before, and Theo starts again with the server, with nothing lost.
